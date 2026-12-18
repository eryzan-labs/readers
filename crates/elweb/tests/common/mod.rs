//! A small local web server for the tests.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

pub type Log = Arc<Mutex<Vec<(String, Instant)>>>;

pub const ARTICLE: &str = "<html><head><title>Post</title></head><body><nav>Home About</nav>\
<article><h1>A post</h1><p>This is the text of the post, long enough to be the main content \
of the page and nothing else.</p><p>A second paragraph keeps the article clearly ahead of the \
menu.</p></article><footer>Footer</footer></body></html>";

/// Serves a small site and returns its address and the log of requests.
pub fn serve() -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log: Log = Arc::default();
    let (site, requests) = (base.clone(), log.clone());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap() == 0 || header.trim().is_empty() {
                    break;
                }
            }
            requests
                .lock()
                .unwrap()
                .push((path.clone(), Instant::now()));
            let (status, kind, body): (u16, &str, Vec<u8>) = match path.as_str() {
                "/robots.txt" => (
                    200,
                    "text/plain",
                    format!("User-agent: *\nDisallow: /secret\n\nSitemap: {site}/index.xml\n")
                        .into(),
                ),
                "/index.xml" => (
                    200,
                    "application/xml",
                    format!(
                        "<sitemapindex><sitemap><loc>{site}/pages.xml.gz</loc></sitemap>\
                         <sitemap><loc>{site}/gone.xml</loc></sitemap></sitemapindex>"
                    )
                    .into(),
                ),
                "/pages.xml.gz" => {
                    let xml = format!(
                        "<urlset><url><loc>{site}/post</loc></url><url><loc>{site}/latin</loc></url>\
                         <url><loc>{site}/post</loc></url></urlset>"
                    );
                    let mut gz = flate2::write::GzEncoder::new(Vec::new(), Default::default());
                    gz.write_all(xml.as_bytes()).unwrap();
                    (200, "application/gzip", gz.finish().unwrap())
                }
                "/post" | "/secret" => (200, "text/html", ARTICLE.into()),
                "/latin" => (
                    200,
                    "text/html; charset=iso-8859-1",
                    ARTICLE
                        .replace("A post", "Caf\u{e9}")
                        .chars()
                        .map(|c| c as u8)
                        .collect(),
                ),
                "/data" => (200, "application/json", b"{}".to_vec()),
                _ => (404, "text/plain", b"not found".to_vec()),
            };
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    (base, log)
}
