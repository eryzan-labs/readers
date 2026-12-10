//! Prints the extracted Markdown and metadata of an HTML file.
//!
//! ```text
//! cargo run -p elweb --example show -- page.html [https://example.com/page]
//! ```

use std::{env, fs, process};

fn main() {
    let mut args = env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: show <file.html> [url]");
        process::exit(2);
    };
    let html = fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!("cannot read {path}: {e}");
        process::exit(1);
    });
    let doc = match args.next() {
        Some(url) => elweb::extract_from(&html, &url),
        None => elweb::extract(&html),
    };
    eprintln!("{:#?}", doc.meta);
    print!("{}", doc.to_markdown());
}
