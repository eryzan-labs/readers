//! Tests for the `elweb` command.

use std::io::Write;
use std::process::{Command, Output, Stdio};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/blog.html");

fn elweb(args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_elweb"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("elweb runs");
    let mut input = child.stdin.take().expect("stdin");
    if let Some(text) = stdin {
        input.write_all(text.as_bytes()).expect("write stdin");
    }
    drop(input);
    child.wait_with_output().expect("elweb finishes")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("UTF-8 output")
}

#[test]
fn prints_markdown_by_default() {
    let out = elweb(&[FIXTURE], None);
    assert!(out.status.success());
    assert!(stdout(&out).starts_with("# How we cut build times in half\n"));
}

#[test]
fn reads_standard_input() {
    let out = elweb(
        &["--format", "text"],
        Some("<body><article><h1>Hi</h1><p>Some <b>bold</b> text here.</p></article></body>"),
    );
    assert!(out.status.success());
    assert_eq!(stdout(&out), "Hi\n\nSome bold text here.\n");
}

#[test]
fn json_includes_metadata_and_absolute_links() {
    let out = elweb(
        &[
            "--format=json",
            "--url",
            "https://example.com/blog/post",
            FIXTURE,
        ],
        None,
    );
    assert!(out.status.success());
    let json = stdout(&out);
    assert!(json.contains(r#""format": "eldoc""#));
    assert!(json.contains(r#""author": "Asha Rao""#));
    assert!(json.contains("https://example.com/"));
}

#[test]
fn title_option_adds_the_title_once() {
    let html = "<html><head><title>Page title</title></head><body><p>Just one paragraph of text.</p></body></html>";
    let out = elweb(&["--title"], Some(html));
    assert_eq!(
        stdout(&out),
        "# Page title\n\nJust one paragraph of text.\n"
    );
    let out = elweb(&["--title", FIXTURE], None);
    assert_eq!(
        stdout(&out)
            .matches("# How we cut build times in half")
            .count(),
        1
    );
}

#[test]
fn bad_usage_exits_with_code_2() {
    for args in [
        &["--format", "pdf"][..],
        &["--nope"],
        &["a.html", "b.html"],
        &["--url"],
    ] {
        let out = elweb(args, None);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("elweb --help"));
    }
}

#[test]
fn missing_file_exits_with_code_1() {
    let out = elweb(&["no-such-file.html"], None);
    assert_eq!(out.status.code(), Some(1));
}
