//! The `elpdf` command: prints the content of a PDF file.

use std::io::{self, Read, Write};
use std::{env, process};

const USAGE: &str = "\
Prints the content of a PDF file.

Usage: elpdf [OPTIONS] [FILE]

Reads FILE, or standard input when FILE is missing or `-`.

Options:
  -f, --format <FORMAT>   markdown (default), text or json
  -p, --pages <RANGE>     pages to read, such as 3 or 2-10
      --password <PASS>   password of an encrypted PDF
      --headers-footers   keep page numbers and running headers and footers
      --pdfium <PATH>     the PDFium library file (or set ELPDF_PDFIUM)
  -h, --help              print this help
  -V, --version           print the version

Examples:
  elpdf report.pdf
  elpdf --pages 1-5 --format text paper.pdf
  elpdf --format json scan.pdf > scan.json
";

#[derive(Clone, Copy)]
enum Format {
    Markdown,
    Text,
    Json,
}

fn main() {
    let (format, options, file) = parse(env::args().skip(1)).unwrap_or_else(|message| {
        eprintln!("elpdf: {message}\n\nRun `elpdf --help` for usage.");
        process::exit(2);
    });

    let result = match file.as_deref() {
        None | Some("-") => {
            let mut bytes = Vec::new();
            io::stdin()
                .read_to_end(&mut bytes)
                .map_err(elpdf::Error::from)
                .and_then(|_| elpdf::read_with(&bytes, &options))
        }
        Some(path) => elpdf::read_file_with(path, &options),
    };
    let doc = result.unwrap_or_else(|e| {
        eprintln!(
            "elpdf: {}: {e}",
            file.as_deref().unwrap_or("standard input")
        );
        process::exit(1);
    });

    let out = match format {
        Format::Markdown => doc.to_markdown(),
        Format::Text => doc.to_text(),
        Format::Json => doc.to_json() + "\n",
    };
    let mut stdout = io::stdout().lock();
    if let Err(e) = stdout
        .write_all(out.as_bytes())
        .and_then(|()| stdout.flush())
    {
        // A closed pipe (`elpdf file.pdf | head`) is not an error.
        if e.kind() != io::ErrorKind::BrokenPipe {
            eprintln!("elpdf: cannot write output: {e}");
            process::exit(1);
        }
    }
}

fn parse(
    args: impl Iterator<Item = String>,
) -> Result<(Format, elpdf::Options, Option<String>), String> {
    let mut format = Format::Markdown;
    let mut options = elpdf::Options::default();
    let mut file = None;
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
                println!("elpdf {}", elpdf::VERSION);
                process::exit(0);
            }
            "--headers-footers" => options.headers_footers = true,
            "--password" => options.password = Some(value("--password")?),
            "--pdfium" => elpdf::set_library(value("--pdfium")?).map_err(|e| e.to_string())?,
            "-p" | "--pages" => {
                let v = value("--pages")?;
                options.pages = Some(pages(&v).ok_or_else(|| {
                    format!("--pages needs a page or range such as 3 or 2-10, not `{v}`")
                })?);
            }
            "-f" | "--format" => {
                format = match value("--format")?.as_str() {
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
            "-" => file = Some(arg),
            _ if flag.starts_with('-') => return Err(format!("unknown option `{arg}`")),
            _ if file.is_some() => return Err(format!("unexpected argument `{arg}`")),
            _ => file = Some(arg),
        }
    }
    Ok((format, options, file))
}

/// "3" or "2-10".
fn pages(text: &str) -> Option<(u32, u32)> {
    let (first, last) = match text.split_once('-') {
        Some((a, b)) => (a.trim().parse().ok()?, b.trim().parse().ok()?),
        None => {
            let n = text.trim().parse().ok()?;
            (n, n)
        }
    };
    (first >= 1 && first <= last).then_some((first, last))
}
