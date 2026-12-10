//! The `elweb` command: prints the main text of a saved web page.

use std::io::{self, Read, Write};
use std::{env, fs, process};

const USAGE: &str = "\
Prints the main text of a web page, without menus, footers, ads and banners.

Usage: elweb [OPTIONS] [FILE]

Reads FILE, or standard input when FILE is missing or `-`.

Options:
  -f, --format <FORMAT>  markdown (default), text or json
  -u, --url <URL>        the page's address, used to make links absolute
  -t, --title            start the output with the page's title
  -h, --help             print this help
  -V, --version          print the version

Examples:
  elweb page.html
  curl -s https://example.com/post | elweb --url https://example.com/post
  elweb --format json page.html > page.json
";

#[derive(Clone, Copy)]
enum Format {
    Markdown,
    Text,
    Json,
}

struct Options {
    format: Format,
    url: Option<String>,
    title: bool,
    file: Option<String>,
}

fn main() {
    let options = parse(env::args().skip(1)).unwrap_or_else(|message| {
        eprintln!("elweb: {message}\n\nRun `elweb --help` for usage.");
        process::exit(2);
    });

    let bytes = match options.file.as_deref() {
        None | Some("-") => {
            let mut buf = Vec::new();
            io::stdin()
                .read_to_end(&mut buf)
                .map(|_| buf)
                .map_err(|e| format!("cannot read standard input: {e}"))
        }
        Some(path) => fs::read(path).map_err(|e| format!("cannot read {path}: {e}")),
    }
    .unwrap_or_else(|message| {
        eprintln!("elweb: {message}");
        process::exit(1);
    });
    let html = String::from_utf8_lossy(&bytes);

    let doc = match &options.url {
        Some(url) => elweb::extract_from(&html, url),
        None => elweb::extract(&html),
    };

    let mut out = match options.format {
        Format::Markdown => doc.to_markdown(),
        Format::Text => doc.to_text(),
        Format::Json => doc.to_json() + "\n",
    };
    if options.title
        && !matches!(options.format, Format::Json)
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

    let mut stdout = io::stdout().lock();
    if let Err(e) = stdout
        .write_all(out.as_bytes())
        .and_then(|()| stdout.flush())
    {
        // A closed pipe (`elweb page.html | head`) is not an error.
        if e.kind() != io::ErrorKind::BrokenPipe {
            eprintln!("elweb: cannot write output: {e}");
            process::exit(1);
        }
    }
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        format: Format::Markdown,
        url: None,
        title: false,
        file: None,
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
    Ok(options)
}
