// Userscripts and userstyles from Protection > Extensions, run in pages the
// proxy filters (decrypted HTTPS and plain HTTP). The scripts that match a
// page are bundled into one file served from the page's own origin at
// /__cleannet__/us-<generation>-<mask>.js and loaded by a parser-blocking
// <script> right after <head>, so `@run-at document-start` scripts run
// before the page's own scripts.
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub const BUNDLE_PATH: &str = "/__cleannet__/us-";

#[derive(Clone, Debug, Deserialize)]
pub struct Input {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Script text for scripts kept in the UI's state; third-party scripts
    /// are read from <data>/userscripts/<id>.user.js.
    #[serde(default)]
    pub code: Option<String>,
    /// "Userstyle" for CSS.
    #[serde(default)]
    pub kind: String,
}

#[derive(Clone, Debug)]
enum Pattern {
    Glob(String),
    Regex(String),
    /// `@match scheme://host/path`.
    Match { scheme: String, host: String, path: String },
}

#[derive(Clone, Debug)]
struct Script {
    includes: Vec<Pattern>,
    excludes: Vec<Pattern>,
    noframes: bool,
    /// The script wrapped with its GM_* API (ready to concatenate).
    wrapped: String,
}

#[derive(Default)]
struct Store {
    generation: u64,
    signature: u64,
    scripts: Vec<Script>,
    bundles: HashMap<u64, Arc<String>>,
}

fn store() -> &'static Mutex<Store> {
    static S: OnceLock<Mutex<Store>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Store::default()))
}

fn guard() -> std::sync::MutexGuard<'static, Store> {
    store().lock().unwrap_or_else(|p| p.into_inner())
}

/// Read the `// ==UserScript==` block.
fn metadata(code: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in code.lines().take(2000) {
        let t = line.trim();
        if t.starts_with("// ==UserScript==") || t.starts_with("/* ==UserStyle==") || t.starts_with("// ==UserStyle==") {
            inside = true;
            continue;
        }
        if t.starts_with("// ==/UserScript==") || t.starts_with("==/UserStyle==") || t.starts_with("// ==/UserStyle==") {
            break;
        }
        if !inside {
            continue;
        }
        let t = t.trim_start_matches("//").trim();
        if let Some(rest) = t.strip_prefix('@') {
            let (k, v) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            out.push((k.to_string(), v.trim().to_string()));
        }
    }
    out
}

fn pattern(text: &str, is_match: bool) -> Option<Pattern> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if t.len() > 2 && t.starts_with('/') && t.ends_with('/') {
        return Some(Pattern::Regex(t[1..t.len() - 1].to_string()));
    }
    if is_match {
        if t == "<all_urls>" {
            return Some(Pattern::Glob("http*://*".to_string()));
        }
        let (scheme, rest) = t.split_once("://")?;
        let (host, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/*"),
        };
        return Some(Pattern::Match {
            scheme: scheme.to_ascii_lowercase(),
            host: host.to_ascii_lowercase(),
            path: path.to_string(),
        });
    }
    Some(Pattern::Glob(t.to_string()))
}

/// `*` matches any run of characters; everything else is literal.
fn glob_match(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark) = (usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && p[pi] != b'*' && p[pi].eq_ignore_ascii_case(&t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = pi;
            mark = ti;
            pi += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

/// Minimal regex support for `@include /.../`: treated as a glob of its
/// literal parts (`.*` -> `*`), which over-approximates rarely used forms.
fn regex_as_glob(re: &str) -> String {
    let mut g = String::new();
    let mut chars = re.trim_start_matches('^').trim_end_matches('$').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    g.push(n);
                }
            }
            '.' if chars.peek() == Some(&'*') || chars.peek() == Some(&'+') => {
                chars.next();
                g.push('*');
            }
            '.' | '?' | '(' | ')' | '|' | '[' | ']' | '+' | '{' | '}' => g.push('*'),
            _ => g.push(c),
        }
    }
    format!("*{g}*")
}

fn pattern_matches(p: &Pattern, url: &str) -> bool {
    match p {
        Pattern::Glob(g) => glob_match(g, url),
        Pattern::Regex(r) => glob_match(&regex_as_glob(r), url),
        Pattern::Match { scheme, host, path } => {
            let Some((u_scheme, rest)) = url.split_once("://") else { return false };
            let u_scheme = u_scheme.to_ascii_lowercase();
            let scheme_ok = match scheme.as_str() {
                "*" => u_scheme == "http" || u_scheme == "https",
                s => s == u_scheme,
            };
            if !scheme_ok {
                return false;
            }
            let (u_host, u_path) = match rest.find('/') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, "/"),
            };
            let u_host = u_host.split(':').next().unwrap_or("").to_ascii_lowercase();
            let host_ok = if host == "*" {
                true
            } else if let Some(base) = host.strip_prefix("*.") {
                u_host == base || u_host.ends_with(&format!(".{base}"))
            } else {
                u_host == *host
            };
            host_ok && glob_match(path, u_path)
        }
    }
}

fn js_string(s: &str) -> String {
    serde_json::to_string(s)
        .unwrap_or_else(|_| "\"\"".to_string())
        .replace("</", "<\\/")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Wrap a userscript with the GM_* API it may use. Values are kept in the
/// page's localStorage under a per-script prefix.
fn wrap_script(id: &str, name: &str, version: &str, run_at: &str, resources: &[(String, String)], code: &str) -> String {
    let res: serde_json::Map<String, serde_json::Value> = resources
        .iter()
        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
        .collect();
    let info = serde_json::json!({
        "script": { "name": name, "version": version, "namespace": "cleannet" },
        "scriptHandler": "CleanNet",
        "version": env!("CARGO_PKG_VERSION"),
    });
    let start = match run_at {
        "document-end" | "document-body" => "function(f){if(document.readyState==='loading'){document.addEventListener('DOMContentLoaded',f,{once:true})}else{f()}}",
        "document-idle" | "context-menu" | "" => "function(f){if(document.readyState==='complete'){setTimeout(f,0)}else{window.addEventListener('load',function(){setTimeout(f,0)},{once:true})}}",
        _ => "function(f){f()}",
    };
    format!(
        r#"
/* CleanNet userscript: {id} */
(function(){{"use strict";
var PREFIX="__cleannet_gm_"+{id_js}+"_";var RES={res};var GM_info={info};
var ls=function(){{try{{return window.localStorage}}catch(e){{return null}}}};
var GM_getValue=function(k,d){{var s=ls();if(!s)return d;var v=s.getItem(PREFIX+k);if(v===null)return d;try{{return JSON.parse(v)}}catch(e){{return d}}}};
var GM_setValue=function(k,v){{var s=ls();if(s)try{{s.setItem(PREFIX+k,JSON.stringify(v))}}catch(e){{}}}};
var GM_deleteValue=function(k){{var s=ls();if(s)s.removeItem(PREFIX+k)}};
var GM_listValues=function(){{var s=ls(),o=[];if(!s)return o;for(var i=0;i<s.length;i++){{var k=s.key(i);if(k&&k.indexOf(PREFIX)===0)o.push(k.slice(PREFIX.length))}}return o}};
var GM_getResourceURL=function(n){{return RES[n]||""}};
var GM_getResourceText=function(){{return ""}};
var GM_addStyle=function(css){{var st=document.createElement("style");st.textContent=css;(document.head||document.documentElement).appendChild(st);return st}};
var GM_addElement=function(p,t,a){{if(typeof p==="string"){{a=t;t=p;p=document.head||document.documentElement}}var e=document.createElement(t);Object.keys(a||{{}}).forEach(function(k){{if(k==="textContent")e.textContent=a[k];else e.setAttribute(k,a[k])}});p.appendChild(e);return e}};
var GM_openInTab=function(u){{return window.open(u,"_blank")}};
var GM_setClipboard=function(t){{try{{navigator.clipboard.writeText(String(t))}}catch(e){{}}}};
var GM_log=function(){{try{{console.log.apply(console,arguments)}}catch(e){{}}}};
var GM_notification=function(){{}};var GM_registerMenuCommand=function(){{return 0}};var GM_unregisterMenuCommand=function(){{}};
var GM_xmlhttpRequest=function(d){{d=d||{{}};var c=new AbortController();
fetch(d.url,{{method:d.method||"GET",headers:d.headers,body:d.data,credentials:d.anonymous?"omit":"include",signal:c.signal}}).then(function(r){{return r.text().then(function(t){{var o={{readyState:4,status:r.status,statusText:r.statusText,responseText:t,response:t,finalUrl:r.url,responseHeaders:Array.from(r.headers).map(function(h){{return h[0]+": "+h[1]}}).join("\r\n")}};if(d.responseType==="json"){{try{{o.response=JSON.parse(t)}}catch(e){{}}}}if(d.onload)d.onload(o);if(d.onloadend)d.onloadend(o)}})}}).catch(function(e){{if(d.onerror)d.onerror({{error:String(e),status:0}})}});return{{abort:function(){{c.abort()}}}}}};
var GM={{info:GM_info,getValue:function(k,d){{return Promise.resolve(GM_getValue(k,d))}},setValue:function(k,v){{return Promise.resolve(GM_setValue(k,v))}},deleteValue:function(k){{return Promise.resolve(GM_deleteValue(k))}},listValues:function(){{return Promise.resolve(GM_listValues())}},getResourceUrl:function(n){{return Promise.resolve(GM_getResourceURL(n))}},addStyle:GM_addStyle,addElement:GM_addElement,openInTab:GM_openInTab,setClipboard:GM_setClipboard,notification:GM_notification,registerMenuCommand:GM_registerMenuCommand,xmlHttpRequest:function(d){{return new Promise(function(ok,no){{var x=Object.assign({{}},d);x.onload=function(r){{if(d.onload)d.onload(r);ok(r)}};x.onerror=function(r){{if(d.onerror)d.onerror(r);no(r)}};GM_xmlhttpRequest(x)}})}}}};
var unsafeWindow=window;
({start})(function(){{try{{
{code}
}}catch(e){{try{{console.warn("[CleanNet] userscript "+{id_js}+" failed:",e)}}catch(_){{}}}}}});
}})();
"#,
        id = id.replace("*/", ""),
        id_js = js_string(id),
        res = serde_json::Value::Object(res),
        info = info,
        start = start,
        code = code,
    )
}

fn wrap_style(id: &str, css: &str) -> String {
    format!(
        "\n/* CleanNet userstyle: {} */\n(function(){{var st=document.createElement('style');st.textContent={};(document.head||document.documentElement).appendChild(st)}})();\n",
        id.replace("*/", ""),
        js_string(css)
    )
}

/// A file-safe script id (letters, digits, '-', '_').
pub fn safe_id(id: &str) -> Option<&str> {
    (!id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(id)
}

pub fn file_for(id: &str) -> Option<std::path::PathBuf> {
    Some(crate::paths::data_dir().join("userscripts").join(format!("{}.user.js", safe_id(id)?)))
}

/// Scripts downloaded into <data>/userscripts (AdGuard's and ones added by URL).
fn third_party_code(id: &str) -> Option<String> {
    std::fs::read_to_string(file_for(id)?).ok()
}

/// Replace the set of enabled userscripts/userstyles. Returns how many can
/// run and the ids that have no code yet (third-party scripts not
/// downloaded).
pub fn configure(inputs: Vec<Input>) -> (usize, Vec<String>) {
    let mut scripts = Vec::new();
    let mut missing = Vec::new();
    for input in inputs.into_iter().take(64) {
        let code = match input.code.clone().filter(|c| !c.trim().is_empty()).or_else(|| third_party_code(&input.id)) {
            Some(c) => c,
            None => {
                missing.push(input.id.clone());
                continue;
            }
        };
        let meta = metadata(&code);
        let get_all = |key: &str| meta.iter().filter(|(k, _)| k == key).map(|(_, v)| v.clone()).collect::<Vec<_>>();
        let get = |key: &str| meta.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default();
        let mut includes: Vec<Pattern> = get_all("match").iter().filter_map(|m| pattern(m, true)).collect();
        includes.extend(get_all("include").iter().filter_map(|m| pattern(m, false)));
        let mut excludes: Vec<Pattern> = get_all("exclude").iter().filter_map(|m| pattern(m, false)).collect();
        excludes.extend(get_all("exclude-match").iter().filter_map(|m| pattern(m, true)));
        if includes.is_empty() {
            includes.push(Pattern::Glob("http*://*".to_string()));
        }
        let is_style = input.kind.eq_ignore_ascii_case("userstyle") || meta.is_empty() && !code.contains("function") && code.contains('{') && !code.contains("=>");
        let wrapped = if is_style {
            wrap_style(&input.id, &code)
        } else {
            let resources: Vec<(String, String)> = get_all("resource")
                .iter()
                .filter_map(|r| r.split_once(char::is_whitespace).map(|(n, u)| (n.to_string(), u.trim().to_string())))
                .collect();
            let name = if input.name.is_empty() { get("name") } else { input.name.clone() };
            wrap_script(&input.id, &name, &get("version"), &get("run-at"), &resources, &code)
        };
        scripts.push(Script {
            includes,
            excludes,
            noframes: meta.iter().any(|(k, _)| k == "noframes"),
            wrapped,
        });
    }
    let count = scripts.len();
    // Unchanged scripts keep their bundle URLs (and the browser's cache).
    let signature = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for sc in &scripts {
            sc.wrapped.hash(&mut h);
            sc.noframes.hash(&mut h);
        }
        h.finish()
    };
    let mut s = guard();
    if s.signature != signature || s.scripts.len() != count {
        s.generation += 1;
        s.signature = signature;
        s.scripts = scripts;
        s.bundles.clear();
    }
    (count, missing)
}

/// The bundle path for a page, if any enabled script matches its URL.
pub fn bundle_path_for(url: &str, is_frame: bool) -> Option<String> {
    let s = guard();
    let mut mask = 0u64;
    for (i, sc) in s.scripts.iter().enumerate() {
        if is_frame && sc.noframes {
            continue;
        }
        if sc.includes.iter().any(|p| pattern_matches(p, url)) && !sc.excludes.iter().any(|p| pattern_matches(p, url)) {
            mask |= 1u64 << i;
        }
    }
    (mask != 0).then(|| format!("{BUNDLE_PATH}{}-{mask:x}.js", s.generation))
}

/// Bundle body for `/__cleannet__/us-<generation>-<mask>.js`.
pub fn bundle(path: &str) -> Option<Arc<String>> {
    let rest = path.strip_prefix(BUNDLE_PATH)?.split(['?', '#']).next()?.strip_suffix(".js")?;
    let (generation, mask) = rest.split_once('-')?;
    let generation: u64 = generation.parse().ok()?;
    let mask = u64::from_str_radix(mask, 16).ok()?;
    let mut s = guard();
    if generation != s.generation {
        return None;
    }
    if let Some(b) = s.bundles.get(&mask) {
        return Some(Arc::clone(b));
    }
    if mask >> s.scripts.len().min(63) != 0 && s.scripts.len() < 64 {
        return None;
    }
    let mut body = String::from("/* CleanNet userscripts */\n");
    for (i, sc) in s.scripts.iter().enumerate() {
        if mask & (1u64 << i) != 0 {
            body.push_str(&sc.wrapped);
        }
    }
    let body = Arc::new(body);
    if s.bundles.len() > 64 {
        s.bundles.clear();
    }
    s.bundles.insert(mask, Arc::clone(&body));
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_like_a_userscript_manager() {
        let code = "// ==UserScript==\n// @name Test\n// @match *://*.example.com/*\n// @exclude *://shop.example.com/*\n// @run-at document-start\n// ==/UserScript==\nwindow.__ran = GM_getValue('x', 1);";
        let (n, missing) = configure(vec![
            Input { id: "t1".into(), name: String::new(), code: Some(code.into()), kind: "Userscript".into() },
            Input { id: "extra-missing-test".into(), name: String::new(), code: None, kind: String::new() },
        ]);
        assert_eq!(n, 1);
        assert_eq!(missing, vec!["extra-missing-test".to_string()]);
        let p = bundle_path_for("https://www.example.com/a", false).expect("matches subdomain");
        assert!(bundle_path_for("https://example.com/", false).is_some(), "*.host matches the bare host");
        assert!(bundle_path_for("https://shop.example.com/x", false).is_none(), "excluded");
        assert!(bundle_path_for("https://other.org/", false).is_none());
        let body = bundle(&p).unwrap();
        assert!(body.contains("window.__ran = GM_getValue('x', 1);"));
        assert!(body.contains("GM_setValue"));
        assert!(bundle(&p.replace(".js", "0.js")).is_none());
        assert!(glob_match("*wikipedia.org*", "https://en.wikipedia.org/wiki/X"));
        assert!(glob_match("http*://*/*", "http://a.b/c"));
        let m = pattern("https://*.google.com/*", true).unwrap();
        assert!(pattern_matches(&m, "https://mail.google.com/x"));
        assert!(!pattern_matches(&m, "https://evil.com/x.google.com/"));
        assert!(!pattern_matches(&m, "http://mail.google.com/x"));
    }
}
