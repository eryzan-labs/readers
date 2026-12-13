//! Tests for the `elpdf` command.

mod common;

use std::io::Write;
use std::process::{Command, Output, Stdio};

use common::*;

fn elpdf(args: &[&str], stdin: Option<&[u8]>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_elpdf"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("elpdf runs");
    let mut input = child.stdin.take().expect("stdin");
    if let Some(bytes) = stdin {
        input.write_all(bytes).expect("write stdin");
    }
    drop(input);
    child.wait_with_output().expect("elpdf finishes")
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("UTF-8 output")
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("UTF-8 errors")
}

#[test]
fn help_and_version() {
    let out = elpdf(&["--help"], None);
    assert!(out.status.success());
    assert!(stdout(&out).starts_with("Prints the content of a PDF file."));
    let out = elpdf(&["-V"], None);
    assert_eq!(
        stdout(&out),
        format!("elpdf {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn usage_errors_exit_with_2() {
    for args in [
        &["--pages", "0"][..],
        &["--pages", "5-2"],
        &["--format", "pdf"],
        &["--nope"],
        &["a.pdf", "b.pdf"],
    ] {
        let out = elpdf(args, None);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(stderr(&out).contains("elpdf --help"), "{args:?}");
    }
}

#[test]
fn not_a_pdf_exits_with_1() {
    let out = elpdf(&[], Some(b"plain text"));
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stderr(&out),
        "elpdf: standard input: not a PDF file, or too damaged to open\n"
    );
}

#[test]
fn reads_standard_input_and_a_page_range() {
    if !pdfium() {
        return;
    }
    let bytes = pdf(
        &[
            vec![t(72.0, 700.0, 11.0, "First page text.")],
            vec![t(72.0, 700.0, 11.0, "Second page text.")],
        ],
        None,
    );
    let out = elpdf(&[], Some(&bytes));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "First page text.\n\nSecond page text.\n");
    let out = elpdf(&["--pages", "2", "--format", "text", "-"], Some(&bytes));
    assert_eq!(stdout(&out), "Second page text.\n");
    let json = stdout(&elpdf(&["-f", "json", "-p", "1-1"], Some(&bytes)));
    let compact: String = json.split_whitespace().collect();
    assert!(
        compact.contains(r#""origin":{"type":"page","page":1}"#),
        "{json}"
    );
}

#[test]
fn missing_library_is_explained() {
    let bytes = pdf(&[vec![t(72.0, 700.0, 11.0, "Text.")]], None);
    let out = Command::new(env!("CARGO_BIN_EXE_elpdf"))
        .args(["--pdfium", "/no/such/libpdfium.so", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            c.stdin.take().unwrap().write_all(&bytes)?;
            c.wait_with_output()
        })
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("PDFium library not found"),
        "{}",
        stderr(&out)
    );
}
