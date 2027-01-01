//! Sorts open tabs into stacks such as Shopping, and recognises short videos.
//! The lists live here, on the computer: no address is ever looked up online.

use std::collections::BTreeMap;
use url::Url;

/// An entry ending in "." matches every country version of a site: "amazon." is
/// amazon.in and amazon.co.uk. Entertainment is left out on purpose.
const RULES: [(&str, &[&str]); 7] = [
    ("Shopping", &[
        "amazon.", "flipkart.com", "myntra.com", "ajio.com", "meesho.com", "nykaa.com", "croma.com",
        "reliancedigital.in", "tatacliq.com", "jiomart.com", "snapdeal.com", "ebay.", "etsy.com", "ikea.",
        "aliexpress.", "walmart.com", "target.com", "bestbuy.com", "argos.co.uk", "currys.co.uk",
        "johnlewis.com", "asos.com", "zara.com", "hm.com", "uniqlo.com", "decathlon.", "nike.com", "adidas.",
    ]),
    ("Travel", &[
        "booking.com", "makemytrip.com", "goibibo.com", "cleartrip.com", "ixigo.com", "irctc.co.in", "goindigo.in",
        "airindia.com", "redbus.in", "skyscanner.", "kayak.", "expedia.", "agoda.com", "airbnb.", "tripadvisor.",
        "etihad.com", "emirates.com", "trainline.com", "thetrainline.com",
    ]),
    ("Food", &["swiggy.com", "zomato.com", "blinkit.com", "zeptonow.com", "bigbasket.com", "deliveroo.", "ubereats.com", "just-eat.co.uk"]),
    ("Jobs", &["indeed.", "naukri.com", "glassdoor.", "reed.co.uk", "totaljobs.com", "foundit.in", "wellfound.com", "jobs.ac.uk"]),
    ("Code", &[
        "github.com", "gitlab.com", "stackoverflow.com", "crates.io", "docs.rs", "npmjs.com", "pypi.org",
        "developer.mozilla.org", "hackthebox.com", "tryhackme.com",
    ]),
    ("Documents", &["docs.google.com", "drive.google.com", "notion.so", "onedrive.live.com", "dropbox.com", "overleaf.com"]),
    ("Research", &["wikipedia.org", "arxiv.org", "scholar.google.", "researchgate.net", "sciencedirect.com", "ieee.org", "springer.com", "jstor.org"]),
];

pub fn names() -> Vec<&'static str> {
    RULES.iter().map(|r| r.0).collect()
}

pub fn host(url: &str) -> Option<String> {
    let u = Url::parse(url).ok()?;
    Some(u.host_str()?.trim_start_matches("www.").to_string())
}

fn matches(host: &str, rule: &str) -> bool {
    if let Some(name) = rule.strip_suffix('.') {
        // What follows the name must look like a country ending, not another site.
        let Some(at) = host.find(name) else { return false };
        let starts = at == 0 || host.as_bytes()[at - 1] == b'.';
        let rest = &host[at + name.len()..];
        return starts && rest.starts_with('.') && rest.split('.').skip(1).all(|p| p.len() <= 3);
    }
    host == rule || host.strip_suffix(rule).is_some_and(|h| h.ends_with('.'))
}

/// The person's own choices win. An empty name means "never stack this site".
pub fn stack_for(url: &str, own: &BTreeMap<String, String>) -> Option<String> {
    let h = host(url)?;
    if let Some(name) = own.get(&h) {
        return (!name.is_empty()).then(|| name.clone());
    }
    let path = Url::parse(url).ok()?.path().to_string();
    if h.contains("amazon.") && path.contains("/video") {
        return None;
    }
    if h == "linkedin.com" && path.starts_with("/jobs") {
        return Some("Jobs".into());
    }
    RULES.iter().find(|(_, sites)| sites.iter().any(|s| matches(&h, s))).map(|r| r.0.into())
}

/// Vertical, short-form video: YouTube Shorts, Instagram reels, TikTok.
pub fn is_short(url: &str) -> bool {
    let (Some(h), Ok(u)) = (host(url), Url::parse(url)) else { return false };
    let p = u.path();
    match h.trim_start_matches("m.") {
        "youtube.com" => p.len() > 8 && p.starts_with("/shorts/"),
        "instagram.com" => p.starts_with("/reel/") || p.starts_with("/reels/"),
        "tiktok.com" => p.contains("/video/"),
        _ => false,
    }
}

/// Carries on a YouTube video from where it was.
pub fn at_time(url: &str, seconds: u64) -> String {
    let Ok(mut u) = Url::parse(url) else { return url.into() };
    if seconds < 5 || u.path() != "/watch" || !host(url).is_some_and(|h| h.ends_with("youtube.com")) {
        return url.into();
    }
    let rest: Vec<(String, String)> = u.query_pairs().filter(|(k, _)| k != "t").map(|(k, v)| (k.into(), v.into())).collect();
    u.query_pairs_mut().clear().extend_pairs(rest).append_pair("t", &format!("{seconds}s"));
    u.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(u: &str) -> Option<String> {
        stack_for(u, &BTreeMap::new())
    }
    #[test]
    fn sorts() {
        for u in ["https://www.amazon.in/dp/1", "https://amazon.co.uk/", "https://www.flipkart.com/x", "https://www.ebay.de/"] {
            assert_eq!(s(u).as_deref(), Some("Shopping"), "{u}");
        }
        assert_eq!(s("https://en.wikipedia.org/wiki/X").as_deref(), Some("Research"));
        for u in ["https://www.youtube.com/", "https://netflix.com/", "https://www.primevideo.com/", "https://www.amazon.com/gp/video/x",
                  "https://amazon.evilsite.com/", "https://notflipkart.com/", "nilku:notes"] {
            assert_eq!(s(u), None, "{u}");
        }
    }
    #[test]
    fn own_rules_win() {
        let own = BTreeMap::from([("amazon.in".into(), String::new()), ("a.com".into(), "Recipes".into())]);
        assert_eq!(stack_for("https://www.amazon.in/", &own), None);
        assert_eq!(stack_for("https://a.com/", &own).as_deref(), Some("Recipes"));
    }
    #[test]
    fn video() {
        assert!(is_short("https://www.youtube.com/shorts/abc"));
        assert!(is_short("https://www.instagram.com/reel/abc/"));
        assert!(!is_short("https://www.youtube.com/watch?v=abc"));
        assert!(!is_short("https://evil.com/shorts/abc"));
        assert_eq!(at_time("https://www.youtube.com/watch?v=a&t=3s", 90), "https://www.youtube.com/watch?v=a&t=90s");
        assert_eq!(at_time("https://netflix.com/watch/1", 90), "https://netflix.com/watch/1");
    }
}
