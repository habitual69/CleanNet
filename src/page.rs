// Helpers for page-level filtering in the decrypting proxy: request context
// (who loaded this request), where to inject into an HTML document, and how
// to let the injected <style>/<script> through the page's Content-Security-
// Policy without weakening it for anything else.

use std::collections::HashMap;

/// The JavaScript runtime shared with the browser extension.
pub const RUNTIME_JS: &str = include_str!("../extension/chrome/runtime.js");
/// The page-corner shield button and menu (shared with the extension).
pub const ASSISTANT_JS: &str = include_str!("../extension/chrome/assistant.js");

#[derive(Clone, Debug, Default)]
pub struct ReqCtx {
    /// Sec-Fetch-Dest ("document", "iframe", "script", "image", "empty"...).
    pub dest: String,
    /// Some(true) when the request comes from another site.
    pub third_party: Option<bool>,
    /// The site of the page that made the request (the request host itself
    /// for top-level documents).
    pub page_host: Option<String>,
    /// The request is a navigation that may return an HTML document.
    pub is_document: bool,
}

/// Approximate registrable domain: the last two labels, or three for common
/// two-level public suffixes such as co.uk / com.au / co.in.
pub fn registrable(host: &str) -> &str {
    let host = host.trim_end_matches('.');
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() <= 2 {
        return host;
    }
    let n = labels.len();
    let sld = labels[n - 2];
    let tld = labels[n - 1];
    let take = if tld.len() == 2
        && matches!(sld, "co" | "com" | "net" | "org" | "gov" | "ac" | "edu" | "ne" | "or" | "go" | "gob" | "nic")
    {
        3
    } else {
        2
    };
    let skip: usize = labels[..n - take].iter().map(|l| l.len() + 1).sum();
    &host[skip..]
}

fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next()?
    } else {
        authority.split(':').next()?
    };
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

pub fn request_ctx(headers: &HashMap<String, String>, req_host: &str, method: &str) -> ReqCtx {
    let dest = headers
        .get("sec-fetch-dest")
        .map(|v| v.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let accept = headers.get("accept").map(|v| v.to_ascii_lowercase()).unwrap_or_default();
    let mode = headers
        .get("sec-fetch-mode")
        .map(|v| v.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let is_document = method == "GET"
        && (matches!(dest.as_str(), "document" | "iframe" | "frame")
            || (dest.is_empty() && mode.is_empty() && accept.contains("text/html")));
    let initiator = headers
        .get("origin")
        .filter(|o| o.as_str() != "null")
        .and_then(|o| url_host(o))
        .or_else(|| headers.get("referer").and_then(|r| url_host(r)));
    let page_host = if dest == "document" || (dest.is_empty() && is_document) {
        Some(req_host.to_ascii_lowercase())
    } else {
        initiator.clone()
    };
    let third_party = match headers.get("sec-fetch-site").map(|v| v.trim().to_ascii_lowercase()) {
        Some(site) if site == "cross-site" => Some(true),
        Some(site) if site == "same-site" || site == "same-origin" || site == "none" => Some(false),
        _ => initiator
            .as_deref()
            .map(|i| registrable(i) != registrable(&req_host.to_ascii_lowercase())),
    };
    ReqCtx {
        dest,
        third_party,
        page_host,
        is_document,
    }
}

fn find_ci(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()].eq_ignore_ascii_case(needle))
}

/// Position right after an opening tag (`<head ...>`), skipping `<header>`.
fn after_tag(buf: &[u8], tag: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(pos) = find_ci(buf, tag, from) {
        let next = buf.get(pos + tag.len()).copied();
        match next {
            Some(b'>') => return Some(pos + tag.len() + 1),
            Some(c) if c.is_ascii_whitespace() || c == b'/' => {
                let end = buf[pos..].iter().position(|&b| b == b'>')?;
                return Some(pos + end + 1);
            }
            None => return None,
            _ => from = pos + 1,
        }
    }
    None
}

/// Where to insert the injection into a document's first bytes. `None`
/// means "read more first". Never inserts before `<!doctype>` (that would
/// switch the page into quirks mode).
pub fn injection_point(buf: &[u8], complete: bool) -> Option<usize> {
    if let Some(pos) = after_tag(buf, b"<head") {
        return Some(pos);
    }
    let give_up = complete
        || buf.len() >= 256 * 1024
        || find_ci(buf, b"<body", 0).is_some()
        || find_ci(buf, b"<script", 0).is_some();
    if !give_up {
        return None;
    }
    if let Some(pos) = after_tag(buf, b"<html") {
        return Some(pos);
    }
    if let Some(start) = find_ci(buf, b"<!doctype", 0) {
        if let Some(end) = buf[start..].iter().position(|&b| b == b'>') {
            return Some(start + end + 1);
        }
    }
    Some(0)
}

pub fn sha256_b64(data: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, data);
    base64(digest.as_ref())
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Allow exactly our inline script/style through each policy in a
/// Content-Security-Policy header value, by hash. A directive that already
/// allows all inline code ('unsafe-inline' without nonces/hashes) is left
/// alone: adding a hash there would switch 'unsafe-inline' off and break the
/// page's own inline code.
///
/// `style_url` (the shared generic stylesheet on this origin) is added as a
/// source to the style directive; a URL source never relaxes anything else.
/// `script_ext` = (nonce, same-origin path source) for the external
/// userscript bundle: the nonce is used where the policy relies on nonces,
/// hashes or 'strict-dynamic', the path source otherwise.
pub fn patch_csp(value: &str, script_hash: &str, style_hash: &str, style_url: &str, script_ext: Option<(&str, &str)>) -> String {
    value
        .split(',')
        .map(|policy| patch_policy(policy, script_hash, style_hash, style_url, script_ext))
        .collect::<Vec<_>>()
        .join(",")
}

fn patch_policy(policy: &str, script_hash: &str, style_hash: &str, style_url: &str, script_ext: Option<(&str, &str)>) -> String {
    let mut directives: Vec<(String, Vec<String>)> = policy
        .split(';')
        .filter(|d| !d.trim().is_empty())
        .map(|d| {
            let mut parts = d.split_whitespace();
            let name = parts.next().unwrap_or("").to_ascii_lowercase();
            (name, parts.map(|p| p.to_string()).collect())
        })
        .collect();
    let has = |dirs: &Vec<(String, Vec<String>)>, n: &str| dirs.iter().any(|(name, _)| name == n);
    let pick = |dirs: &Vec<(String, Vec<String>)>, kind: &str| -> Option<String> {
        let elem = format!("{kind}-src-elem");
        let src = format!("{kind}-src");
        if has(dirs, &elem) {
            Some(elem)
        } else if has(dirs, &src) {
            Some(src)
        } else if has(dirs, "default-src") {
            Some("default-src".to_string())
        } else {
            None
        }
    };
    for (kind, hash, url) in [("script", script_hash, ""), ("style", style_hash, style_url)] {
        let Some(target) = pick(&directives, kind) else { continue };
        if let Some((_, values)) = directives.iter_mut().find(|(n, _)| *n == target) {
            let lower: Vec<String> = values.iter().map(|v| v.to_ascii_lowercase()).collect();
            let has_inline = lower.iter().any(|v| v == "'unsafe-inline'");
            let has_restrictor = lower.iter().any(|v| {
                v.starts_with("'nonce-") || v.starts_with("'sha") || v == "'strict-dynamic'"
            });
            let add_hash = !hash.is_empty() && !(has_inline && !has_restrictor);
            let ext = if kind == "script" { script_ext } else { None };
            if !add_hash && url.is_empty() && ext.is_none() {
                continue;
            }
            values.retain(|v| !v.eq_ignore_ascii_case("'none'"));
            if add_hash {
                values.push(format!("'sha256-{hash}'"));
            }
            if !url.is_empty() {
                values.push(url.to_string());
            }
            if let Some((nonce, path)) = ext {
                if has_restrictor {
                    values.push(format!("'nonce-{nonce}'"));
                } else {
                    values.push(path.to_string());
                }
            }
        }
    }
    let leading = if policy.starts_with(' ') { " " } else { "" };
    let body = directives
        .into_iter()
        .map(|(n, v)| if v.is_empty() { n } else { format!("{n} {}", v.join(" ")) })
        .collect::<Vec<_>>()
        .join("; ");
    format!("{leading}{body}")
}

/// The HTML parser replaces CR LF and lone CR with LF before a script or
/// style's text is hashed for CSP, so hash the same text.
fn normalize_newlines(s: &str) -> std::borrow::Cow<'_, str> {
    if s.contains('\r') {
        std::borrow::Cow::Owned(s.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}

/// A fresh random CSP nonce.
/// 128 random bits as hex, for use in URL paths.
pub fn random_token() -> String {
    let mut b = [0u8; 16];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn random_nonce() -> String {
    let mut b = [0u8; 16];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut b);
    base64(&b)
}

/// JSON safe to place inside an inline <script>: no `</script>`, no HTML
/// comment openers, no JS line terminators.
pub fn script_json(value: &serde_json::Value) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "{}".to_string())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub struct Injection {
    pub html: Vec<u8>,
    pub script_hash: String,
    pub style_hash: String,
}

/// Build the `<link>` + `<style>` + `<script>` block for a page.
/// `generic_href` is the same-origin URL of the shared generic stylesheet.
pub fn build_injection(
    css: &str,
    cfg: &serde_json::Value,
    js_rules: &[String],
    generic_href: Option<&str>,
) -> Injection {
    let mut html = String::new();
    let mut style_hash = String::new();
    if let Some(href) = generic_href {
        html.push_str("<link rel=\"stylesheet\" href=\"");
        html.push_str(href);
        html.push_str("\">");
    }
    if !css.is_empty() {
        // The selectors were checked for "</" when the index was built.
        // Browsers turn CR LF / CR into LF before hashing for CSP: do the same.
        let css = normalize_newlines(css);
        style_hash = sha256_b64(css.as_bytes());
        html.push_str("<style>");
        html.push_str(&css);
        html.push_str("</style>");
    }
    let mut script = String::with_capacity(RUNTIME_JS.len() + 4096);
    script.push_str("(function(){");
    script.push_str(RUNTIME_JS);
    script.push_str("\ncleannetRuntime(");
    script.push_str(&script_json(cfg));
    script.push_str(");");
    for js in js_rules {
        if js.contains("</") {
            continue;
        }
        script.push_str("\ntry{");
        script.push_str(js);
        script.push_str("\n}catch(e){}");
    }
    script.push_str("\n})();");
    let script = normalize_newlines(&script);
    let script_hash = sha256_b64(script.as_bytes());
    html.push_str("<script>");
    html.push_str(&script);
    html.push_str("</script>");
    Injection {
        html: html.into_bytes(),
        script_hash,
        style_hash,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn registrable_domain_handles_common_suffixes() {
        assert_eq!(registrable("www.example.com"), "example.com");
        assert_eq!(registrable("a.b.example.co.uk"), "example.co.uk");
        assert_eq!(registrable("example.com"), "example.com");
    }

    #[test]
    fn third_party_context_comes_from_fetch_metadata_or_referer() {
        let ctx = request_ctx(&h(&[("sec-fetch-site", "cross-site"), ("sec-fetch-dest", "script")]), "ads.example", "GET");
        assert_eq!(ctx.third_party, Some(true));
        assert_eq!(ctx.dest, "script");
        let ctx = request_ctx(&h(&[("referer", "https://news.site.com/a")]), "cdn.site.com", "GET");
        assert_eq!(ctx.third_party, Some(false));
        assert_eq!(ctx.page_host.as_deref(), Some("news.site.com"));
        let ctx = request_ctx(&h(&[("sec-fetch-dest", "document"), ("sec-fetch-site", "none")]), "example.com", "GET");
        assert!(ctx.is_document);
        assert_eq!(ctx.page_host.as_deref(), Some("example.com"));
    }

    #[test]
    fn injection_goes_after_head_and_never_before_doctype() {
        let doc = b"<!DOCTYPE html><html lang=en><head><meta charset=utf-8>";
        let pos = injection_point(doc, false).unwrap();
        assert_eq!(&doc[..pos], b"<!DOCTYPE html><html lang=en><head>");
        assert_eq!(injection_point(b"<!doctype html><html><hea", false), None);
        let doc = b"<!doctype html><header>x</header><body>";
        let pos = injection_point(doc, true).unwrap();
        assert_eq!(&doc[..pos], b"<!doctype html>");
        let doc = b"<HTML><HEAD data-x=1>";
        assert_eq!(injection_point(doc, false), Some(doc.len()));
    }

    #[test]
    fn injected_text_is_hashed_as_browsers_see_it() {
        let inj = build_injection("a{b:c}\r\n", &serde_json::json!({}), &["x=1;\r\ny=2;".to_string()], None);
        let html = String::from_utf8(inj.html).unwrap();
        assert!(!html.contains('\r'));
        let script = html.split("<script>").nth(1).unwrap().split("</script>").next().unwrap();
        assert_eq!(inj.script_hash, sha256_b64(script.as_bytes()));
    }

    #[test]
    fn csp_gets_hashes_only_where_needed() {
        let p = patch_csp("default-src 'self'; script-src 'self' 'nonce-abc'", "S", "T", "", None);
        assert!(p.contains("script-src 'self' 'nonce-abc' 'sha256-S'"));
        assert!(p.contains("default-src 'self' 'sha256-T'"), "{p}");
        let p = patch_csp("script-src 'self' 'unsafe-inline'", "S", "T", "", None);
        assert_eq!(p, "script-src 'self' 'unsafe-inline'");
        let p = patch_csp("img-src *", "S", "T", "", None);
        assert_eq!(p, "img-src *");
        let p = patch_csp("script-src 'none'", "S", "", "", None);
        assert_eq!(p, "script-src 'sha256-S'");
        let p = patch_csp("style-src 'unsafe-inline'", "", "T", "https://a.com/__cleannet__/", None);
        assert_eq!(p, "style-src 'unsafe-inline' https://a.com/__cleannet__/");
        // The userscript bundle: a nonce where the policy relies on nonces or
        // 'strict-dynamic', the same-origin path otherwise.
        let ext = Some(("N0", "https://a.com/__cleannet__/"));
        let p = patch_csp("script-src 'nonce-x' 'strict-dynamic'", "S", "", "", ext);
        assert!(p.contains("'nonce-N0'") && !p.contains("__cleannet__"), "{p}");
        let p = patch_csp("script-src 'self' 'unsafe-inline'", "S", "", "", ext);
        assert!(p.contains("https://a.com/__cleannet__/") && !p.contains("'nonce-N0'"), "{p}");
        assert!(!p.contains("sha256"), "inline stays allowed without hashes: {p}");
    }

    #[test]
    fn script_json_cannot_close_the_script_tag() {
        let v = serde_json::json!({"x": "</script><script>alert(1)</script>"});
        let s = script_json(&v);
        assert!(!s.contains("</"));
        assert!(!s.contains('<'));
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn injection_hash_matches_script_text() {
        let inj = build_injection(".ad{display:none!important}", &serde_json::json!({}), &[], Some("/__cleannet__/generic-1.css"));
        let html = String::from_utf8(inj.html).unwrap();
        let start = html.find("<script>").unwrap() + 8;
        let end = html.rfind("</script>").unwrap();
        assert_eq!(sha256_b64(html[start..end].as_bytes()), inj.script_hash);
        assert!(!RUNTIME_JS.contains("</script"), "runtime must not close its own tag");
    }
}
