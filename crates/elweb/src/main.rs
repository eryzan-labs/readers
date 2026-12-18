//! The `elweb` command: prints the main text of a web page.

use std::io::{self, Read, Write};
#[cfg(feature = "fetch")]
use std::path::Path;
use std::path::PathBuf;
use std::{env, fs, process};

use eldoc::Document;

const USAGE: &str = "\
Prints the main text of a web page, without menus, footers, ads and banners.

Usage: elweb [OPTIONS] [FILE | URL]
       elweb --sitemap <URL> [OPTIONS]

Reads FILE, a page at URL, or standard input when neither is given or FILE
is `-`. Pages on the web are read politely: robots.txt is obeyed and requests
to a site are spaced out.

Options:
  -f, --format <FORMAT>  markdown (default), text or json
  -u, --url <URL>        the page's address, used to make links absolute
  -t, --title            start the output with the page's title
  -h, --help             print this help
  -V, --version          print the version

Many pages:
  -s, --sitemap <URL>    read every page in a sitemap; for a site's home page,
                         its sitemaps are found from robots.txt
      --list             only print the pages' addresses
  -o, --out <DIR>        write one file per page into DIR
  -n, --max-pages <N>    read at most N pages
      --delay <SECONDS>  least time between requests to a site (default 1)

Without --out, pages are printed one after another: JSON one document a line,
Markdown and text separated by a line with `---`.

Examples:
  elweb page.html
  elweb https://example.com/blog/post
  elweb --sitemap https://example.com --list
  elweb --sitemap https://example.com/sitemap.xml --out pages --format json
";

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Markdown,
    Text,
    Json,
}

#[cfg(feature = "fetch")]
impl Format {
    fn extension(self) -> &'static str {
        match self {
            Format::Markdown => "md",
            Format::Text => "txt",
            Format::Json => "json",
        }
    }
}

struct Options {
    format: Format,
    url: Option<String>,
    title: bool,
    file: Option<String>,
    sitemap: Option<String>,
    list: bool,
    out: Option<PathBuf>,
    max_pages: Option<usize>,
    delay: Option<f64>,
}

fn main() {
    let options = parse(env::args().skip(1)).unwrap_or_else(|message| {
        eprintln!("elweb: {message}\n\nRun `elweb --help` for usage.");
        process::exit(2);
    });
    let result = if options.sitemap.is_some() {
        many(&options)
    } else {
        one(&options)
    };
    if let Err(message) = result {
        eprintln!("elweb: {message}");
        process::exit(1);
    }
}

fn is_web(arg: &str) -> bool {
    arg.starts_with("http://") || arg.starts_with("https://")
}

/// Reads one page from a file, standard input or the web.
fn one(options: &Options) -> Result<(), String> {
    let doc = match options.file.as_deref() {
        Some(url) if is_web(url) => fetch_one(url, options)?,
        file => {
            let bytes = match file {
                None | Some("-") => {
                    let mut buf = Vec::new();
                    io::stdin()
                        .read_to_end(&mut buf)
                        .map(|_| buf)
                        .map_err(|e| format!("cannot read standard input: {e}"))
                }
                Some(path) => fs::read(path).map_err(|e| format!("cannot read {path}: {e}")),
            }?;
            let html = String::from_utf8_lossy(&bytes);
            match &options.url {
                Some(url) => elweb::extract_from(&html, url),
                None => elweb::extract(&html),
            }
        }
    };
    write_stdout(&render(&doc, options))
}

#[cfg(feature = "fetch")]
fn fetcher(options: &Options) -> elweb::Fetcher {
    let fetcher = elweb::Fetcher::new();
    match options.delay {
        Some(secs) => fetcher.delay(std::time::Duration::from_secs_f64(secs)),
        None => fetcher,
    }
}

#[cfg(feature = "fetch")]
fn fetch_one(url: &str, options: &Options) -> Result<Document, String> {
    fetcher(options).read(url).map_err(|e| e.to_string())
}

#[cfg(not(feature = "fetch"))]
fn fetch_one(_: &str, _: &Options) -> Result<Document, String> {
    Err(NO_FETCH.into())
}

#[cfg(not(feature = "fetch"))]
const NO_FETCH: &str = "this elweb was built without the `fetch` feature, so it cannot read \
                        pages from the web; save the page and pass the file";

/// Reads every page of a sitemap.
#[cfg(feature = "fetch")]
fn many(options: &Options) -> Result<(), String> {
    let start = options.sitemap.as_deref().unwrap_or_default();
    let mut fetcher = fetcher(options);
    let parsed = url::Url::parse(start).map_err(|_| format!("not a web address: {start}"))?;
    let sitemaps = if matches!(parsed.path(), "" | "/") {
        fetcher.sitemaps(start).map_err(|e| e.to_string())?
    } else {
        vec![start.to_owned()]
    };
    let mut pages = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for sitemap in &sitemaps {
        match fetcher.sitemap(sitemap) {
            Ok(found) => {
                for page in found {
                    if seen.insert(page.clone()) {
                        pages.push(page);
                    }
                }
            }
            Err(e) if sitemaps.len() > 1 => eprintln!("elweb: skipped {sitemap}: {e}"),
            Err(e) => return Err(e.to_string()),
        }
    }
    if let Some(max) = options.max_pages {
        pages.truncate(max);
    }
    if options.list {
        return write_stdout(&pages.iter().map(|p| format!("{p}\n")).collect::<String>());
    }
    if let Some(dir) = &options.out {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }

    let mut names = std::collections::HashSet::new();
    let (mut read, mut failed) = (0, 0);
    for (i, page) in pages.iter().enumerate() {
        let doc = match fetcher.read(page) {
            Ok(doc) => doc,
            Err(e) => {
                eprintln!("elweb: skipped {e}");
                failed += 1;
                continue;
            }
        };
        let text = render(&doc, options);
        match &options.out {
            Some(dir) => {
                let path = file_name(dir, page, options.format, &mut names);
                fs::write(&path, &text)
                    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                eprintln!("[{}/{}] {page} -> {}", i + 1, pages.len(), path.display());
            }
            None => {
                let separator = match options.format {
                    Format::Json => "",
                    _ if read == 0 => "",
                    _ => "\n---\n\n",
                };
                let text = match options.format {
                    Format::Json => doc.to_json_line() + "\n",
                    _ => text,
                };
                write_stdout(&format!("{separator}{text}"))?;
            }
        }
        read += 1;
    }
    eprintln!(
        "elweb: read {read} of {} pages ({failed} skipped)",
        pages.len()
    );
    Ok(())
}

#[cfg(not(feature = "fetch"))]
fn many(_: &Options) -> Result<(), String> {
    Err(NO_FETCH.into())
}

/// A file name for a page: its host and path, made safe, without repeats.
#[cfg(feature = "fetch")]
fn file_name(
    dir: &Path,
    page: &str,
    format: Format,
    taken: &mut std::collections::HashSet<String>,
) -> PathBuf {
    let rest = page.split_once("://").map_or(page, |(_, r)| r);
    let mut stem: String = rest
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    stem = stem.trim_matches(['-', '.']).to_owned();
    while stem.contains("--") {
        stem = stem.replace("--", "-");
    }
    stem.truncate(150);
    if stem.is_empty() {
        stem = "page".into();
    }
    let mut name = stem.clone();
    let mut n = 2;
    while !taken.insert(name.clone()) {
        name = format!("{stem}-{n}");
        n += 1;
    }
    dir.join(format!("{name}.{}", format.extension()))
}

fn render(doc: &Document, options: &Options) -> String {
    let mut out = match options.format {
        Format::Markdown => doc.to_markdown(),
        Format::Text => doc.to_text(),
        Format::Json => doc.to_json() + "\n",
    };
    if options.title
        && options.format != Format::Json
        && let Some(title) = doc.meta.title.as_deref()
    {
        let heading = match options.format {
            Format::Markdown => format!("# {title}\n\n"),
            _ => format!("{title}\n\n"),
        };
        if !out.starts_with(&heading) {
            out.insert_str(0, &heading);
        }
    }
    out
}

fn write_stdout(text: &str) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        // A closed pipe (`elweb page.html | head`) is not an error.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => process::exit(0),
        Err(e) => Err(format!("cannot write output: {e}")),
        Ok(()) => Ok(()),
    }
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        format: Format::Markdown,
        url: None,
        title: false,
        file: None,
        sitemap: None,
        list: false,
        out: None,
        max_pages: None,
        delay: None,
    };
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => {
                (flag.to_owned(), Some(value.to_owned()))
            }
            _ => (arg.clone(), None),
        };
        let mut value = |name: &str| {
            inline
                .clone()
                .or_else(|| args.next())
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match flag.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                process::exit(0);
            }
            "-V" | "--version" => {
                println!("elweb {}", env!("CARGO_PKG_VERSION"));
                process::exit(0);
            }
            "-t" | "--title" => options.title = true,
            "-u" | "--url" => options.url = Some(value("--url")?),
            "-s" | "--sitemap" => options.sitemap = Some(value("--sitemap")?),
            "--list" => options.list = true,
            "-o" | "--out" => options.out = Some(PathBuf::from(value("--out")?)),
            "-n" | "--max-pages" => {
                let v = value("--max-pages")?;
                options.max_pages = Some(
                    v.parse()
                        .map_err(|_| format!("--max-pages needs a number, not `{v}`"))?,
                );
            }
            "--delay" => {
                let v = value("--delay")?;
                let secs: f64 = v
                    .parse()
                    .ok()
                    .filter(|s: &f64| s.is_finite() && *s >= 0.0)
                    .ok_or_else(|| format!("--delay needs a number of seconds, not `{v}`"))?;
                options.delay = Some(secs);
            }
            "-f" | "--format" => {
                options.format = match value("--format")?.as_str() {
                    "markdown" | "md" => Format::Markdown,
                    "text" | "txt" => Format::Text,
                    "json" => Format::Json,
                    other => {
                        return Err(format!(
                            "unknown format `{other}` (use markdown, text or json)"
                        ));
                    }
                }
            }
            "-" => options.file = Some(arg),
            _ if flag.starts_with('-') => return Err(format!("unknown option `{arg}`")),
            _ if options.file.is_some() => return Err(format!("unexpected argument `{arg}`")),
            _ => options.file = Some(arg),
        }
    }
    if options.sitemap.is_some() && options.file.is_some() {
        return Err("give either a page or --sitemap, not both".into());
    }
    if options.sitemap.is_none() && (options.list || options.out.is_some()) {
        return Err("--list and --out go with --sitemap".into());
    }
    Ok(options)
}
