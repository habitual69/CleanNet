//! Third-party filter lists: the `!#if` / `!#include` preprocessor directives
//! used by uBlock Origin, AdGuard and EasyList lists, and their headers.
//!
//! Directives are resolved once, when a list is downloaded or imported, so
//! the stored copy is plain rules.

/// Names that are true in `!#if` conditions. CleanNet applies lists the way
/// AdGuard's Windows app does; every other name (env_firefox, ext_ublock,
/// cap_html_filtering, ...) is false, so `!#if !ext_ublock` blocks apply.
const TRUE_NAMES: &[&str] = &["adguard", "adguard_app_windows"];

/// Most `!#include` files one list may pull in, and how deep they may nest.
const MAX_INCLUDES: usize = 40;
const MAX_DEPTH: u8 = 3;

/// Evaluate a `!#if` condition: names, `!`, `&&`, `||` and parentheses.
/// Anything it cannot read counts as false.
pub fn eval_condition(expr: &str) -> bool {
    let tokens = tokenize(expr);
    let mut pos = 0;
    let value = parse_or(&tokens, &mut pos);
    match value {
        Some(v) if pos == tokens.len() => v,
        _ => false,
    }
}

fn tokenize(expr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = expr.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' || c == ')' || c == '!' {
            out.push(c.to_string());
            i += 1;
        } else if (c == '&' || c == '|') && chars.get(i + 1) == Some(&c) {
            out.push(format!("{c}{c}"));
            i += 2;
        } else if c.is_ascii_alphanumeric() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push(chars[start..i].iter().collect());
        } else {
            out.push(c.to_string()); // unreadable: makes the parse fail
            i += 1;
        }
    }
    out
}

fn parse_or(t: &[String], pos: &mut usize) -> Option<bool> {
    let mut v = parse_and(t, pos)?;
    while t.get(*pos).map(String::as_str) == Some("||") {
        *pos += 1;
        let rhs = parse_and(t, pos)?;
        v = v || rhs;
    }
    Some(v)
}

fn parse_and(t: &[String], pos: &mut usize) -> Option<bool> {
    let mut v = parse_not(t, pos)?;
    while t.get(*pos).map(String::as_str) == Some("&&") {
        *pos += 1;
        let rhs = parse_not(t, pos)?;
        v = v && rhs;
    }
    Some(v)
}

fn parse_not(t: &[String], pos: &mut usize) -> Option<bool> {
    match t.get(*pos).map(String::as_str) {
        Some("!") => {
            *pos += 1;
            Some(!parse_not(t, pos)?)
        }
        Some("(") => {
            *pos += 1;
            let v = parse_or(t, pos)?;
            if t.get(*pos).map(String::as_str) != Some(")") {
                return None;
            }
            *pos += 1;
            Some(v)
        }
        Some(name) if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
            *pos += 1;
            Some(TRUE_NAMES.contains(&name))
        }
        _ => None,
    }
}

/// Where `!#include <path>` points, relative to the list at `base`. Only
/// files from the list's own site are allowed, as in uBlock and AdGuard.
pub fn include_url(base: &str, path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() || path.contains("..") || path.contains(char::is_whitespace) {
        return None;
    }
    let origin_end = base.strip_prefix("https://")?.find('/').map(|i| i + "https://".len())?;
    let origin = &base[..origin_end];
    if let Some(rest) = path.strip_prefix("https://") {
        let same = rest.split('/').next() == Some(&origin["https://".len()..]);
        return same.then(|| path.to_string());
    }
    if path.contains("://") {
        return None;
    }
    if let Some(abs) = path.strip_prefix('/') {
        return Some(format!("{origin}/{abs}"));
    }
    let base_path = base.split(['?', '#']).next().unwrap_or(base);
    let dir = &base_path[..base_path.rfind('/')? + 1];
    Some(format!("{dir}{path}"))
}

/// Resolve `!#if`/`!#else`/`!#endif` blocks and, when `base` is a URL,
/// `!#include` files fetched with `fetch`. Without a base (an imported file)
/// includes are left out.
pub fn preprocess(text: &str, base: Option<&str>, fetch: &mut dyn FnMut(&str) -> Result<String, String>) -> String {
    let mut budget = MAX_INCLUDES;
    let mut out = String::with_capacity(text.len());
    expand(text, base, fetch, 0, &mut budget, &mut out);
    out
}

fn expand(
    text: &str,
    base: Option<&str>,
    fetch: &mut dyn FnMut(&str) -> Result<String, String>,
    depth: u8,
    budget: &mut usize,
    out: &mut String,
) {
    // Each open `!#if`: (the block's own condition, now in its `!#else`).
    let mut stack: Vec<(bool, bool)> = Vec::new();
    let active = |stack: &[(bool, bool)]| stack.iter().all(|&(cond, in_else)| cond != in_else);
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(cond) = trimmed.strip_prefix("!#if") {
            if cond.is_empty() || cond.starts_with(char::is_whitespace) {
                stack.push((eval_condition(cond), false));
                continue;
            }
        }
        if trimmed == "!#else" {
            if let Some(top) = stack.last_mut() {
                top.1 = true;
            }
            continue;
        }
        if trimmed == "!#endif" {
            stack.pop();
            continue;
        }
        if !active(&stack) {
            continue;
        }
        if let Some(path) = trimmed.strip_prefix("!#include") {
            let target = base.and_then(|b| include_url(b, path));
            match target {
                Some(url) if depth < MAX_DEPTH && *budget > 0 => {
                    *budget -= 1;
                    match fetch(&url) {
                        Ok(body) => expand(&body, Some(&url), fetch, depth + 1, budget, out),
                        Err(err) => {
                            out.push_str(&format!("! CleanNet: could not include {url}: {err}\n"));
                        }
                    }
                }
                _ => out.push_str(&format!("! CleanNet: skipped include {}\n", path.trim())),
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
}

/// A list's `Title` header (`! Title:` or, in hosts files, `# Title:`).
pub fn title(text: &str) -> Option<String> {
    header(text, "Title")
}

pub fn version(text: &str) -> Option<String> {
    header(text, "Version").or_else(|| header(text, "Last modified")).or_else(|| header(text, "Date"))
}

/// The list's update interval in seconds (`! Expires: 4 days`), 1 h – 14 d.
pub fn expires(text: &str) -> Option<u64> {
    let v = header(text, "Expires")?;
    let mut parts = v.split_whitespace();
    let n: u64 = parts.next()?.parse().ok()?;
    let unit = parts.next().unwrap_or("days").to_ascii_lowercase();
    let secs = if unit.starts_with("hour") { n * 3600 } else { n * 86400 };
    Some(secs.clamp(3600, 14 * 86400))
}

fn header(text: &str, key: &str) -> Option<String> {
    for line in text.lines().take(60) {
        let line = line.trim();
        if line.is_empty() || (line.starts_with('[') && line.ends_with(']')) {
            continue; // blank, or "[Adblock Plus 2.0]"
        }
        let Some(rest) = line.strip_prefix('!').or_else(|| line.strip_prefix('#')) else {
            break; // the rules have started
        };
        let rest = rest.trim_start_matches(['!', '#']).trim();
        if rest.len() > key.len() && rest[..key.len()].eq_ignore_ascii_case(key) {
            if let Some(v) = rest[key.len()..].trim_start().strip_prefix(':') {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.chars().take(120).collect());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_follow_adguard_for_windows() {
        assert!(eval_condition("adguard"));
        assert!(eval_condition(" !ext_ublock"));
        assert!(eval_condition("(adguard && !adguard_ext_safari)"));
        assert!(!eval_condition("env_firefox"));
        assert!(!eval_condition("ext_ublock || env_mobile"));
        assert!(eval_condition("env_mobile || adguard_app_windows"));
        assert!(!eval_condition("adguard &&"));
        assert!(!eval_condition("false"));
    }

    #[test]
    fn includes_stay_on_the_list_site() {
        let base = "https://ublockorigin.github.io/uAssets/filters/filters.txt";
        assert_eq!(include_url(base, "filters-2024.txt").as_deref(), Some("https://ublockorigin.github.io/uAssets/filters/filters-2024.txt"));
        assert_eq!(include_url(base, "/x/y.txt").as_deref(), Some("https://ublockorigin.github.io/x/y.txt"));
        assert_eq!(include_url(base, "https://ublockorigin.github.io/a.txt").as_deref(), Some("https://ublockorigin.github.io/a.txt"));
        assert_eq!(include_url(base, "https://evil.example/a.txt"), None);
        assert_eq!(include_url(base, "../secret.txt"), None);
        assert_eq!(include_url("http://plain.example/list.txt", "a.txt"), None);
    }

    #[test]
    fn preprocess_resolves_blocks_and_includes() {
        let list = "! Title: Test\n||a.example^\n!#if env_firefox\n||firefox-only.example^\n!#else\n||other.example^\n!#endif\n!#if !ext_ublock\n!#if adguard\n||ag.example^\n!#endif\n!#endif\n!#include part.txt\n!#include https://evil.example/x.txt\n";
        let mut fetched = Vec::new();
        let mut fetch = |url: &str| {
            fetched.push(url.to_string());
            Ok("||part.example^\n!#include part.txt\n".to_string())
        };
        let out = preprocess(list, Some("https://lists.example/f/main.txt"), &mut fetch);
        assert!(out.contains("||a.example^"));
        assert!(!out.contains("firefox-only"));
        assert!(out.contains("||other.example^"));
        assert!(out.contains("||ag.example^"));
        assert!(out.contains("||part.example^"));
        assert!(out.contains("skipped include https://evil.example/x.txt"));
        // The self-include stops at the depth limit.
        assert_eq!(fetched.len(), MAX_DEPTH as usize);
        // Imported files cannot fetch.
        let out = preprocess(list, None, &mut |_| Err("no".into()));
        assert!(out.contains("skipped include part.txt"));
    }

    #[test]
    fn reads_headers_from_adblock_and_hosts_lists() {
        assert_eq!(title("! Title: EasyList\n! Expires: 4 days (update frequency)\n||a^").as_deref(), Some("EasyList"));
        assert_eq!(expires("! Title: EasyList\n! Expires: 4 days (update frequency)\n||a^"), Some(4 * 86400));
        assert_eq!(title("# Title: StevenBlack/hosts\n#\n0.0.0.0 a.example").as_deref(), Some("StevenBlack/hosts"));
        assert_eq!(title("[Adblock Plus 2.0]\n! Title: X").as_deref(), Some("X"));
        assert_eq!(title("||a.example^\n! Title: late"), None);
    }
}
