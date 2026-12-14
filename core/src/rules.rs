// WebKit's content rule lists, read: whether a request is blocked by
// shared/shield.json. WebKit (Linux, macOS) compiles the list itself; this
// is for the web view that can't (WebView2, on Windows). Pure, so tested here.

use regex::Regex;

pub struct Rule {
    filter: Regex,
    third_party: bool,
    domains: Vec<String>,
    unblock: bool,
}

pub struct Rules(Vec<Rule>);

/// The address's host, lower case.
fn host(url: &str) -> String {
    crate::address::host(url)
}

/// `*example.com` is the site and everything under it; `example.com` only itself.
fn on(host: &str, domain: &str) -> bool {
    match domain.strip_prefix('*') {
        Some(d) => host == d || host.ends_with(&format!(".{d}")),
        None => host == domain,
    }
}

/// The registrable part, roughly: the last two labels (three under a two-letter one like co.uk).
fn site(host: &str) -> String {
    let labels: Vec<&str> = host.split('.').collect();
    let n = labels.len();
    let keep = if n >= 3 && labels[n - 2].len() <= 3 && labels[n - 1].len() == 2 { 3 } else { 2 };
    labels[n.saturating_sub(keep)..].join(".")
}

impl Rules {
    pub fn parse(json: &str) -> Rules {
        let list: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
        Rules(
            list.iter()
                .filter_map(|r| {
                    let kind = r["action"]["type"].as_str()?;
                    if kind != "block" && kind != "ignore-previous-rules" {
                        return None;
                    }
                    let t = &r["trigger"];
                    Some(Rule {
                        filter: Regex::new(t["url-filter"].as_str()?).ok()?,
                        third_party: t["load-type"].as_array().map_or(false, |l| l.iter().any(|x| x == "third-party")),
                        domains: t["if-domain"]
                            .as_array()
                            .map(|d| d.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                            .unwrap_or_default(),
                        unblock: kind == "ignore-previous-rules",
                    })
                })
                .collect(),
        )
    }

    /// Whether `url`, asked for by the page at `page`, goes no further.
    pub fn blocks(&self, url: &str, page: &str) -> bool {
        let (h, p) = (host(url), host(page));
        let mut blocked = false;
        for r in &self.0 {
            if !r.filter.is_match(url) {
                continue;
            }
            if r.third_party && site(&h) == site(&p) {
                continue;
            }
            if !r.domains.is_empty() && !r.domains.iter().any(|d| on(&p, d)) {
                continue;
            }
            blocked = !r.unblock;
        }
        blocked
    }
}

#[cfg(test)]
mod tests {
    use super::Rules;

    #[test]
    fn shield_rules_read_as_webkit_reads_them() {
        let r = Rules::parse(include_str!("../../shared/shield.json"));
        assert!(r.blocks("https://securepubads.g.doubleclick.net/tag/js/gpt.js", "https://www.theguardian.com/"));
        assert!(r.blocks("https://www.google-analytics.com/analytics.js", "https://example.org/a"));
        // First-party requests are the site's own.
        assert!(!r.blocks("https://www.google-analytics.com/x.js", "https://analytics.google-analytics.com/"));
        assert!(!r.blocks("https://example.org/app.js", "https://example.org/"));
        // YouTube's ad paths, and its own blocker test let through on YouTube alone.
        assert!(r.blocks("https://www.youtube.com/pagead/viewthroughconversion", "https://www.youtube.com/watch?v=1"));
        assert!(!r.blocks("https://static.doubleclick.net/instream/ad_status.js", "https://www.youtube.com/watch"));
        assert!(r.blocks("https://static.doubleclick.net/instream/ad_status.js", "https://example.org/"));
        // SoundCloud's ad script only on SoundCloud.
        assert!(r.blocks("https://cdn.adswizz.com/x.js", "https://soundcloud.com/a"));
        assert!(!r.blocks("https://cdn.adswizz.com/x.js", "https://podcasts.example.org/"));
        assert!(!r.blocks("https://www.bbc.co.uk/news", "https://www.bbc.co.uk/"));
    }
}
