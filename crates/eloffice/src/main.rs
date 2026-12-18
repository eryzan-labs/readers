//! The `eloffice` command: prints the content of a Word, Excel or PowerPoint
//! file.

use std::io::{self, Read, Write};
use std::{env, process};

const USAGE: &str = "\
Prints the content of a Word, Excel or PowerPoint file.

Usage: eloffice [OPTIONS] [FILE]

Reads FILE, or standard input when FILE is missing or `-`.

Options:
  -f, --format <FORMAT>  markdown (default), text or json
      --formulas         Excel: show formulas instead of their values
      --max-rows <N>     Excel: rows per table before splitting (default 500)
      --no-notes         PowerPoint: leave out speaker notes
      --hidden           include hidden sheets and slides
      --comments         Word: include comments, listed at the end
  -h, --help             print this help
  -V, --version          print the version

Examples:
  eloffice report.docx
  eloffice --format text slides.pptx
  eloffice --format json --formulas budget.xlsx > budget.json
";

#[derive(Clone, Copy)]
enum Format {
    Markdown,
    Text,
    Json,
}

fn main() {
    let (format, options, file) = parse(env::args().skip(1)).unwrap_or_else(|message| {
        eprintln!("eloffice: {message}\n\nRun `eloffice --help` for usage.");
        process::exit(2);
    });

    let result = match file.as_deref() {
        None | Some("-") => {
            let mut bytes = Vec::new();
            io::stdin()
                .read_to_end(&mut bytes)
                .map_err(eloffice::Error::from)
                .and_then(|_| eloffice::read_with(&bytes, &options))
        }
        Some(path) => eloffice::read_file_with(path, &options),
    };
    let doc = result.unwrap_or_else(|e| {
        eprintln!(
            "eloffice: {}: {e}",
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
        // A closed pipe (`eloffice file.docx | head`) is not an error.
        if e.kind() != io::ErrorKind::BrokenPipe {
            eprintln!("eloffice: cannot write output: {e}");
            process::exit(1);
        }
    }
}

fn parse(
    args: impl Iterator<Item = String>,
) -> Result<(Format, eloffice::Options, Option<String>), String> {
    let mut format = Format::Markdown;
    let mut options = eloffice::Options::default();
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
                println!("eloffice {}", eloffice::VERSION);
                process::exit(0);
            }
            "--formulas" => options.formulas = true,
            "--no-notes" => options.notes = false,
            "--hidden" => options.hidden = true,
            "--comments" => options.comments = true,
            "--max-rows" => {
                let v = value("--max-rows")?;
                options.max_rows = v
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| format!("--max-rows needs a positive number, not `{v}`"))?;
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
