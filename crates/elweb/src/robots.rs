//! robots.txt rules, as described in RFC 9309.

use std::time::Duration;

/// The rules of one site's robots.txt that apply to elweb.
#[derive(Debug, Default)]
pub(crate) struct Robots {
    /// `(allow, pattern)` pairs.
    rules: Vec<(bool, String)>,
    /// Seconds to wait between requests, if the site asks.
    pub crawl_delay: Option<Duration>,
    /// Sitemaps the site names.
    pub sitemaps: Vec<String>,
}

#[derive(Default)]
struct Group {
    agents: Vec<String>,
    rules: Vec<(bool, String)>,
    crawl_delay: Option<Duration>,
}

impl Robots {
    /// Rules that allow nothing.
    pub fn disallow_all() -> Self {
        Robots {
            rules: vec![(false, "/".into())],
            ..Robots::default()
        }
    }

    /// Reads robots.txt, keeping the group for `token` (the crawler's name,
    /// lower case), or the `*` group when no group names it.
    pub fn parse(text: &str, token: &str) -> Self {
        let mut groups: Vec<Group> = Vec::new();
        let mut sitemaps = Vec::new();
        // A run of user-agent lines starts a group; a rule ends the run.
        let mut in_agents = false;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "user-agent" => {
                    if !in_agents {
                        groups.push(Group::default());
                        in_agents = true;
                    }
                    let name = value.split('/').next().unwrap_or("").trim();
                    if let Some(group) = groups.last_mut() {
                        group.agents.push(name.to_ascii_lowercase());
                    }
                }
                "allow" | "disallow" => {
                    in_agents = false;
                    if let Some(group) = groups.last_mut() {
                        group.rules.push((key == "allow", value.to_owned()));
                    }
                }
                "crawl-delay" => {
                    in_agents = false;
                    if let (Some(group), Ok(secs)) = (groups.last_mut(), value.parse::<f64>())
                        && secs.is_finite()
                        && secs >= 0.0
                    {
                        group.crawl_delay = Some(Duration::from_secs_f64(secs.min(3600.0)));
                    }
                }
                // Sitemap lines belong to no group.
                "sitemap" if !value.is_empty() => sitemaps.push(value.to_owned()),
                _ => {}
            }
        }

        let named = |g: &&Group| !token.is_empty() && g.agents.iter().any(|a| a == token);
        let chosen: Vec<&Group> = if groups.iter().any(|g| named(&g)) {
            groups.iter().filter(named).collect()
        } else {
            groups
                .iter()
                .filter(|g| g.agents.iter().any(|a| a == "*"))
                .collect()
        };
        Robots {
            rules: chosen.iter().flat_map(|g| g.rules.clone()).collect(),
            crawl_delay: chosen.iter().filter_map(|g| g.crawl_delay).max(),
            sitemaps,
        }
    }

    /// Whether `path` (path and query of an address) may be read. The rule
    /// with the longest matching pattern wins; on a tie, allowing wins.
    pub fn allows(&self, path: &str) -> bool {
        if path == "/robots.txt" {
            return true;
        }
        let mut best: Option<(usize, bool)> = None;
        for (allow, pattern) in &self.rules {
            if pattern.is_empty() || !matches(pattern, path) {
                continue;
            }
            let len = pattern.len();
            best = match best {
                Some((l, a)) if l > len || (l == len && a) => Some((l, a)),
                _ => Some((len, *allow)),
            };
        }
        best.is_none_or(|(_, allow)| allow)
    }
}

/// Matches a robots.txt pattern: `*` stands for any characters, and a `$` at
/// the end means the path must end there. Otherwise the pattern is a prefix.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut at = 0;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            if !path.starts_with(part) {
                return false;
            }
            at = part.len();
        } else if i == parts.len() - 1 && anchored {
            // The last part must end the path, after what came before.
            return path.len() >= at + part.len() && path.ends_with(part);
        } else {
            match path[at..].find(part) {
                Some(found) => at += found + part.len(),
                None => return false,
            }
        }
    }
    !anchored || at == path.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROBOTS: &str = "\
# Example
User-agent: *
Disallow: /private/
Allow: /private/open
Crawl-delay: 2

User-agent: badbot
User-agent: elweb
Disallow: /drafts
Allow: /drafts/public$

Sitemap: https://example.com/sitemap.xml
";

    #[test]
    fn the_group_naming_elweb_is_used() {
        let robots = Robots::parse(ROBOTS, "elweb");
        assert!(!robots.allows("/drafts/x"));
        assert!(robots.allows("/drafts/public"));
        assert!(!robots.allows("/drafts/public/more"));
        assert!(robots.allows("/private/x"), "the * group no longer applies");
        assert_eq!(robots.crawl_delay, None);
        assert_eq!(robots.sitemaps, ["https://example.com/sitemap.xml"]);
    }

    #[test]
    fn other_crawlers_use_the_star_group() {
        let robots = Robots::parse(ROBOTS, "otherbot");
        assert!(!robots.allows("/private/x"));
        assert!(robots.allows("/private/open/page"), "the longer rule wins");
        assert!(robots.allows("/drafts/x"));
        assert_eq!(robots.crawl_delay, Some(Duration::from_secs(2)));
    }

    #[test]
    fn patterns_take_wildcards_and_end_marks() {
        assert!(matches("/*.pdf$", "/files/report.pdf"));
        assert!(!matches("/*.pdf$", "/files/report.pdf?x=1"));
        assert!(matches("/search*q=", "/search/all?q=x"));
        assert!(matches("/a", "/abc"));
        assert!(!matches("/a$", "/abc"));
        assert!(matches("/a$", "/a"));
        assert!(matches("*", "/anything"));
    }

    #[test]
    fn no_rules_allow_everything_and_ties_allow() {
        assert!(Robots::default().allows("/x"));
        let robots = Robots::parse("User-agent: *\nDisallow: /x\nAllow: /x\n", "elweb");
        assert!(robots.allows("/x"));
        assert!(!Robots::disallow_all().allows("/x"));
        assert!(Robots::disallow_all().allows("/robots.txt"));
        let empty = Robots::parse("User-agent: *\nDisallow:\n", "elweb");
        assert!(empty.allows("/x"));
    }
}
