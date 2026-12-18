//! Reading pages from the web, politely: robots.txt is obeyed and requests to
//! the same site are spaced out.

use std::collections::{HashMap, HashSet, VecDeque};
use std::error::Error;
use std::fmt;
use std::io::Read;
use std::thread;
use std::time::{Duration, Instant};

use eldoc::Document;
use ureq::ResponseExt;
use url::Url;

use crate::robots::Robots;

/// The `User-Agent` sent by default. Sites can address elweb in robots.txt
/// by its name, `elweb`.
pub const DEFAULT_USER_AGENT: &str = concat!(
    "elweb/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/eryzan-labs/readers)"
);

/// Largest page read, in bytes.
const MAX_PAGE: u64 = 20 * 1024 * 1024;
/// Largest sitemap read, in bytes (the sitemap protocol allows 50 MB).
const MAX_SITEMAP: u64 = 60 * 1024 * 1024;
/// Largest robots.txt read, in bytes (RFC 9309 asks for at least 500 KiB).
const MAX_ROBOTS: u64 = 512 * 1024;
/// Longest `Crawl-delay` honoured, so a site cannot stall a run.
const MAX_CRAWL_DELAY: Duration = Duration::from_secs(30);
/// Most sitemap files read for one sitemap, including nested ones.
const MAX_SITEMAP_FILES: usize = 500;

/// A page read from the web.
#[derive(Debug, Clone)]
pub struct Page {
    /// The page's address after any redirects.
    pub url: String,
    /// The page's HTML, decoded to UTF-8.
    pub html: String,
}

/// Why a page or sitemap could not be read.
#[derive(Debug)]
#[non_exhaustive]
pub enum FetchError {
    /// The address is not a valid `http` or `https` URL.
    InvalidUrl(String),
    /// The site's robots.txt does not allow elweb to read this address.
    Disallowed(String),
    /// The server answered with an error status.
    Status {
        /// The address asked for.
        url: String,
        /// The HTTP status code.
        status: u16,
    },
    /// The address is not an HTML page.
    NotHtml {
        /// The address asked for.
        url: String,
        /// The content type the server gave.
        content_type: String,
    },
    /// The response was larger than elweb reads.
    TooLarge(String),
    /// The request failed: network, TLS or timeout.
    Network {
        /// The address asked for.
        url: String,
        /// What went wrong.
        message: String,
    },
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::InvalidUrl(url) => write!(f, "not an http or https address: {url}"),
            FetchError::Disallowed(url) => write!(f, "robots.txt does not allow reading {url}"),
            FetchError::Status { url, status } => write!(f, "{url}: the server answered {status}"),
            FetchError::NotHtml { url, content_type } => {
                write!(f, "{url} is not an HTML page ({content_type})")
            }
            FetchError::TooLarge(url) => write!(f, "{url} is too large to read"),
            FetchError::Network { url, message } => write!(f, "{url}: {message}"),
        }
    }
}

impl Error for FetchError {}

/// Reads pages and sitemaps from the web.
///
/// A fetcher obeys each site's robots.txt and waits between requests to the
/// same site: one second by default, or longer when robots.txt asks for it
/// with `Crawl-delay` (up to 30 seconds). Keep one fetcher for a whole run so
/// it remembers the rules and timings of every site.
///
/// ```no_run
/// let mut fetcher = elweb::Fetcher::new();
/// for url in fetcher.sitemap("https://example.com/sitemap.xml")? {
///     let doc = fetcher.read(&url)?;
///     println!("{}", doc.to_markdown());
/// }
/// # Ok::<(), elweb::FetchError>(())
/// ```
pub struct Fetcher {
    agent: ureq::Agent,
    token: String,
    delay: Duration,
    robots: HashMap<String, Robots>,
    last: HashMap<String, Instant>,
}

impl Default for Fetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Fetcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fetcher")
            .field("token", &self.token)
            .field("delay", &self.delay)
            .finish_non_exhaustive()
    }
}

impl Fetcher {
    /// A fetcher with the default user agent and a one-second delay.
    pub fn new() -> Self {
        Self::with_user_agent(DEFAULT_USER_AGENT)
    }

    /// A fetcher that sends `user_agent`. Its first word, before any `/`, is
    /// the name looked up in robots.txt.
    pub fn with_user_agent(user_agent: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .user_agent(user_agent)
            .timeout_global(Some(Duration::from_secs(30)))
            .max_redirects(10)
            .http_status_as_error(false)
            .build()
            .new_agent();
        let token = user_agent
            .split(|c: char| c == '/' || c.is_whitespace())
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        Fetcher {
            agent,
            token,
            delay: Duration::from_secs(1),
            robots: HashMap::new(),
            last: HashMap::new(),
        }
    }

    /// Sets the least time between two requests to the same site.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Reads a page and extracts its main content.
    pub fn read(&mut self, url: &str) -> Result<Document, FetchError> {
        let page = self.page(url)?;
        Ok(crate::extract_from(&page.html, &page.url))
    }

    /// Reads a page's HTML.
    pub fn page(&mut self, url: &str) -> Result<Page, FetchError> {
        let parsed = parse(url)?;
        self.check(&parsed)?;
        let response = self.get(&parsed, MAX_PAGE)?;
        let html_type = matches!(
            response.mime.as_deref(),
            None | Some("text/html") | Some("application/xhtml+xml") | Some("text/plain")
        );
        if !html_type {
            return Err(FetchError::NotHtml {
                url: url.to_owned(),
                content_type: response.mime.unwrap_or_default(),
            });
        }
        let html = decode(&response.body, response.charset.as_deref());
        Ok(Page {
            url: response.url,
            html,
        })
    }

    /// Whether the site's robots.txt allows reading `url`.
    pub fn allowed(&mut self, url: &str) -> Result<bool, FetchError> {
        let parsed = parse(url)?;
        Ok(self.robots_for(&parsed)?.allows(&path_of(&parsed)))
    }

    /// Lists the page addresses in a sitemap, following sitemap index files.
    /// Plain XML, gzipped XML and text sitemaps are read. Addresses are listed
    /// once, in the order found.
    pub fn sitemap(&mut self, url: &str) -> Result<Vec<String>, FetchError> {
        let mut queue = VecDeque::from([url.to_owned()]);
        let mut seen_files = HashSet::new();
        let mut seen_pages = HashSet::new();
        let mut pages = Vec::new();
        let mut first = true;
        while let Some(file) = queue.pop_front() {
            if !seen_files.insert(file.clone()) || seen_files.len() > MAX_SITEMAP_FILES {
                continue;
            }
            let entries = match self.sitemap_file(&file) {
                Ok(entries) => entries,
                // The sitemap asked for must be readable; a broken nested one
                // is skipped.
                Err(e) if first => return Err(e),
                Err(_) => continue,
            };
            first = false;
            match entries {
                Sitemap::Index(files) => queue.extend(files),
                Sitemap::Pages(urls) => {
                    for url in urls {
                        if seen_pages.insert(url.clone()) {
                            pages.push(url);
                        }
                    }
                }
            }
        }
        Ok(pages)
    }

    /// Finds a site's sitemaps: those named in its robots.txt, or
    /// `/sitemap.xml` when there are none.
    pub fn sitemaps(&mut self, site: &str) -> Result<Vec<String>, FetchError> {
        let parsed = parse(site)?;
        let named = self.robots_for(&parsed)?.sitemaps.clone();
        if !named.is_empty() {
            return Ok(named);
        }
        let mut fallback = parsed;
        fallback.set_path("/sitemap.xml");
        fallback.set_query(None);
        fallback.set_fragment(None);
        Ok(vec![fallback.to_string()])
    }

    fn sitemap_file(&mut self, url: &str) -> Result<Sitemap, FetchError> {
        let parsed = parse(url)?;
        self.check(&parsed)?;
        let response = self.get(&parsed, MAX_SITEMAP)?;
        let mut body = response.body;
        // A `.xml.gz` file is gzip data, not a gzip-encoded response.
        if body.starts_with(&[0x1f, 0x8b]) {
            let mut unzipped = Vec::new();
            flate2::read::GzDecoder::new(&body[..])
                .take(MAX_SITEMAP)
                .read_to_end(&mut unzipped)
                .map_err(|e| FetchError::Network {
                    url: url.to_owned(),
                    message: format!("cannot unzip the sitemap: {e}"),
                })?;
            body = unzipped;
        }
        Ok(parse_sitemap(&String::from_utf8_lossy(&body)))
    }

    fn check(&mut self, url: &Url) -> Result<(), FetchError> {
        if self.robots_for(url)?.allows(&path_of(url)) {
            Ok(())
        } else {
            Err(FetchError::Disallowed(url.to_string()))
        }
    }

    fn robots_for(&mut self, url: &Url) -> Result<&Robots, FetchError> {
        let origin = url.origin().ascii_serialization();
        if !self.robots.contains_key(&origin) {
            let robots_url = parse(&format!("{origin}/robots.txt"))?;
            let robots = match self.get(&robots_url, MAX_ROBOTS) {
                Ok(response) => {
                    Robots::parse(&String::from_utf8_lossy(&response.body), &self.token)
                }
                // No robots.txt: everything is allowed (RFC 9309, 2.3.1.3).
                Err(FetchError::Status { status, .. }) if (400..500).contains(&status) => {
                    Robots::default()
                }
                // An unreachable robots.txt means nothing may be read
                // (RFC 9309, 2.3.1.4).
                Err(FetchError::Status { .. }) => Robots::disallow_all(),
                Err(e) => return Err(e),
            };
            self.robots.insert(origin.clone(), robots);
        }
        Ok(&self.robots[&origin])
    }

    fn get(&mut self, url: &Url, limit: u64) -> Result<Response, FetchError> {
        let origin = url.origin().ascii_serialization();
        let wait = self
            .robots
            .get(&origin)
            .and_then(|r| r.crawl_delay)
            .map_or(self.delay, |d| d.min(MAX_CRAWL_DELAY).max(self.delay));
        if let Some(last) = self.last.get(&origin) {
            let since = last.elapsed();
            if since < wait {
                thread::sleep(wait - since);
            }
        }
        let result = self.agent.get(url.as_str()).call();
        self.last.insert(origin, Instant::now());
        let network = |e: ureq::Error| FetchError::Network {
            url: url.to_string(),
            message: e.to_string(),
        };
        let mut response = result.map_err(network)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(FetchError::Status {
                url: url.to_string(),
                status,
            });
        }
        let final_url = response.get_uri().to_string();
        let mime = response.body().mime_type().map(str::to_ascii_lowercase);
        let charset = response.body().charset().map(str::to_owned);
        let body = response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| match e {
                ureq::Error::BodyExceedsLimit(_) => FetchError::TooLarge(url.to_string()),
                e => network(e),
            })?;
        Ok(Response {
            url: final_url,
            mime,
            charset,
            body,
        })
    }
}

struct Response {
    url: String,
    mime: Option<String>,
    charset: Option<String>,
    body: Vec<u8>,
}

fn parse(url: &str) -> Result<Url, FetchError> {
    match Url::parse(url) {
        Ok(u) if matches!(u.scheme(), "http" | "https") && u.host().is_some() => Ok(u),
        _ => Err(FetchError::InvalidUrl(url.to_owned())),
    }
}

/// The path and query that robots.txt rules are matched against.
fn path_of(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_owned(),
    }
}

/// Decodes HTML bytes: the header's charset first, then a byte order mark or a
/// `<meta charset>` in the first kilobytes, then UTF-8.
fn decode(bytes: &[u8], header: Option<&str>) -> String {
    let encoding = header
        .and_then(|c| encoding_rs::Encoding::for_label(c.as_bytes()))
        .or_else(|| encoding_rs::Encoding::for_bom(bytes).map(|(e, _)| e))
        .or_else(|| meta_charset(&bytes[..bytes.len().min(4096)]))
        .unwrap_or(encoding_rs::UTF_8);
    encoding.decode_with_bom_removal(bytes).0.into_owned()
}

fn meta_charset(head: &[u8]) -> Option<&'static encoding_rs::Encoding> {
    let text = String::from_utf8_lossy(head).to_ascii_lowercase();
    let at = text.find("charset=")? + "charset=".len();
    let label: String = text[at..]
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
        .collect();
    encoding_rs::Encoding::for_label(label.as_bytes())
}

/// What a sitemap file lists.
#[derive(Debug, PartialEq)]
enum Sitemap {
    /// Other sitemap files.
    Index(Vec<String>),
    /// Pages.
    Pages(Vec<String>),
}

fn parse_sitemap(text: &str) -> Sitemap {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.starts_with('<') {
        // A text sitemap: one address per line.
        let urls = trimmed
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("http://") || l.starts_with("https://"))
            .map(str::to_owned)
            .collect();
        return Sitemap::Pages(urls);
    }
    let mut locs = Vec::new();
    let mut index = false;
    let mut rest = trimmed;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let end = rest
            .find(['>', ' ', '\t', '\n', '\r', '/'])
            .unwrap_or(rest.len());
        let name = &rest[..end];
        let local = name.rsplit(':').next().unwrap_or(name);
        if local == "sitemapindex" {
            index = true;
        }
        if local != "loc" {
            continue;
        }
        let Some(close) = rest.find('>') else { break };
        rest = &rest[close + 1..];
        let value = if let Some(cdata) = rest.strip_prefix("<![CDATA[") {
            let end = cdata.find("]]>").unwrap_or(cdata.len());
            cdata[..end].to_owned()
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            unescape(&rest[..end])
        };
        let value = value.trim();
        if !value.is_empty() {
            locs.push(value.to_owned());
        }
    }
    if index {
        Sitemap::Index(locs)
    } else {
        Sitemap::Pages(locs)
    }
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sitemap_lists_its_pages() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>https://example.com/a?x=1&amp;y=2</loc><lastmod>2026-01-01</lastmod></url>
  <url><loc>
    https://example.com/b
  </loc></url>
  <url><loc><![CDATA[https://example.com/c&d]]></loc></url>
</urlset>"#;
        assert_eq!(
            parse_sitemap(xml),
            Sitemap::Pages(vec![
                "https://example.com/a?x=1&y=2".into(),
                "https://example.com/b".into(),
                "https://example.com/c&d".into(),
            ])
        );
    }

    #[test]
    fn a_sitemap_index_lists_sitemaps() {
        let xml = r#"<sm:sitemapindex xmlns:sm="http://www.sitemaps.org/schemas/sitemap/0.9">
  <sm:sitemap><sm:loc>https://example.com/posts.xml</sm:loc></sm:sitemap>
</sm:sitemapindex>"#;
        assert_eq!(
            parse_sitemap(xml),
            Sitemap::Index(vec!["https://example.com/posts.xml".into()])
        );
    }

    #[test]
    fn a_text_sitemap_has_one_address_a_line() {
        let text = "https://example.com/a\n\n  https://example.com/b \nnot a url\n";
        assert_eq!(
            parse_sitemap(text),
            Sitemap::Pages(vec![
                "https://example.com/a".into(),
                "https://example.com/b".into()
            ])
        );
    }

    #[test]
    fn pages_are_decoded_from_their_charset() {
        let latin = b"<html><head><meta charset=\"iso-8859-1\"></head><body>caf\xe9</body></html>";
        assert!(decode(latin, None).contains("café"));
        assert!(decode("café".as_bytes(), None).contains("café"));
        assert!(decode(b"caf\xe9", Some("windows-1252")).contains("café"));
    }

    #[test]
    fn only_web_addresses_are_read() {
        assert!(parse("https://example.com/").is_ok());
        assert!(matches!(
            parse("ftp://example.com/"),
            Err(FetchError::InvalidUrl(_))
        ));
        assert!(matches!(parse("page.html"), Err(FetchError::InvalidUrl(_))));
    }
}
