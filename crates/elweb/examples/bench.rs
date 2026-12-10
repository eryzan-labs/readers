//! Runs elweb on a folder of HTML files for the benchmark in `bench/`.
//!
//! ```text
//! cargo run --release -p elweb --example bench -- <html-dir> <output.json>
//! ```
//!
//! Writes `{"version": ..., "output": {"<id>": {"articleBody": "..."}}}`, the
//! format used by the Article Extraction Benchmark, and prints timing to stderr.

use std::time::{Duration, Instant};
use std::{env, fs, process};

use eldoc::{BlockKind, Document};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [dir, out] = args.as_slice() else {
        eprintln!("usage: bench <html-dir> <output.json>");
        process::exit(2);
    };

    let mut paths: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| fail(&format!("cannot read {dir}: {e}")))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "html"))
        .collect();
    paths.sort();

    let mut output = serde_json::Map::new();
    let mut total = Duration::ZERO;
    let mut bytes = 0usize;
    for path in &paths {
        let html = fs::read_to_string(path)
            .unwrap_or_else(|e| fail(&format!("cannot read {}: {e}", path.display())));
        bytes += html.len();
        let start = Instant::now();
        let doc = elweb::extract(&html);
        total += start.elapsed();

        let id = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        output.insert(id, serde_json::json!({ "articleBody": article_body(doc) }));
    }

    let result = serde_json::json!({ "version": elweb_version(), "output": output });
    fs::write(
        out,
        serde_json::to_string_pretty(&result).expect("valid JSON"),
    )
    .unwrap_or_else(|e| fail(&format!("cannot write {out}: {e}")));

    let n = paths.len().max(1) as f64;
    eprintln!(
        "elweb: {} pages, {:.1} MB, {:.1} ms total, {:.2} ms per page",
        paths.len(),
        bytes as f64 / 1e6,
        total.as_secs_f64() * 1e3,
        total.as_secs_f64() * 1e3 / n,
    );
}

/// The article text without its title heading, which the benchmark stores separately.
fn article_body(mut doc: Document) -> String {
    if let (Some(title), Some(first)) = (&doc.meta.title, doc.blocks.first())
        && let BlockKind::Heading { .. } = first.kind
    {
        let heading = Document::new().with(first.clone()).to_text();
        if heading.trim() == title.trim() {
            doc.blocks.remove(0);
        }
    }
    doc.to_text()
}

fn elweb_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    process::exit(1);
}
