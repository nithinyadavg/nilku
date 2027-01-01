//! Turns whatever was typed in the command bar into a web address.

use url::{Host, Url};

pub const ENGINES: [(&str, &str); 4] = [
    ("Google", "https://www.google.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Startpage", "https://www.startpage.com/sp/search?query="),
    ("Brave Search", "https://search.brave.com/search?q="),
];

pub fn resolve(input: &str, engine: &str) -> String {
    let text = input.trim();
    if text.starts_with("http://") || text.starts_with("https://") {
        if let Ok(u) = Url::parse(text) {
            return u.into();
        }
    }
    if !text.contains(char::is_whitespace) {
        if let Some(u) = as_host(text) {
            return u;
        }
    }
    let base = ENGINES
        .iter()
        .find(|e| e.0 == engine)
        .unwrap_or(&ENGINES[0])
        .1;
    let query: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
    format!("{base}{query}")
}

/// "example.com/x" and "localhost:3000" are addresses; "cats" and "file:///x" are not.
fn as_host(text: &str) -> Option<String> {
    let url = Url::parse(&format!("https://{text}")).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let typed_host = text.split(['/', '?', '#']).next()?;
    let local = match url.host()? {
        Host::Domain("localhost") => true,
        Host::Domain(d) => {
            let tld = d.rsplit('.').next()?;
            if !d.contains('.') || tld.len() < 2 || !typed_host.contains('.') {
                return None;
            }
            false
        }
        // "3.14" parses as an IP address, so insist on all four parts.
        Host::Ipv4(ip) => {
            if typed_host.matches('.').count() != 3 {
                return None;
            }
            ip.is_loopback() || ip.is_private()
        }
        Host::Ipv6(ip) => ip.is_loopback(),
    };
    Some(if local { format!("http://{text}") } else { url.into() })
}

/// Pages may only navigate to ordinary web content, never to local files or other apps.
pub fn allowed(url: &str) -> bool {
    ["https:", "http:", "about:", "blob:", "data:"]
        .iter()
        .any(|s| url.starts_with(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(s: &str) -> String {
        resolve(s, "DuckDuckGo")
    }
    #[test]
    fn addresses() {
        assert_eq!(r("example.com"), "https://example.com/");
        assert_eq!(r("  example.com/a?b=1 "), "https://example.com/a?b=1");
        assert_eq!(r("http://example.com"), "http://example.com/");
        assert_eq!(r("localhost:3000/x"), "http://localhost:3000/x");
        assert_eq!(r("192.168.1.1"), "http://192.168.1.1");
    }
    #[test]
    fn searches() {
        for s in ["cats", "3.14", "what is rust.", "file:///etc/passwd", "javascript:alert(1)", "me@example.com", "data:text/html,x"] {
            assert!(r(s).starts_with("https://duckduckgo.com/?q="), "{s} -> {}", r(s));
        }
        assert_eq!(r("a&b c"), "https://duckduckgo.com/?q=a%26b+c");
    }
    #[test]
    fn blocks_local() {
        assert!(!allowed("file:///etc/passwd"));
        assert!(!allowed("nilku://localhost/"));
        assert!(allowed("https://a.b"));
    }
}
