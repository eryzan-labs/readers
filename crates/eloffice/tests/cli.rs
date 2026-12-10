//! Tests for the `eloffice` command.

mod common;

use std::io::Write;
use std::process::{Command, Output, Stdio};

use common::*;

fn eloffice(args: &[&str], stdin: Option<&[u8]>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_eloffice"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("eloffice runs");
    let mut input = child.stdin.take().expect("stdin");
    if let Some(bytes) = stdin {
        input.write_all(bytes).expect("write stdin");
    }
    drop(input);
    child.wait_with_output().expect("eloffice finishes")
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("UTF-8 output")
}

#[test]
fn reads_a_file_and_keeps_its_name() {
    let dir = std::env::temp_dir().join(format!("eloffice-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("notes.docx");
    std::fs::write(&path, docx(&para("Heading1", "Minutes"), &[], &[])).unwrap();
    let out = eloffice(&[path.to_str().unwrap()], None);
    assert!(out.status.success());
    assert_eq!(stdout(&out), "# Minutes\n");
    let json = stdout(&eloffice(
        &["--format", "json", path.to_str().unwrap()],
        None,
    ));
    assert!(json.contains(r#""source": "notes.docx""#), "{json}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reads_standard_input_with_options() {
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Total</t></is></c><c r="B1"><f>1+1</f><v>2</v></c></row>"#;
    let bytes = xlsx(&[("S", "visible", rows)], &[]);
    let plain = stdout(&eloffice(&["--format=text"], Some(&bytes)));
    assert!(plain.contains("Total\t2"), "{plain}");
    let formulas = stdout(&eloffice(&["--formulas"], Some(&bytes)));
    assert!(formulas.contains("=1+1"), "{formulas}");
}

#[test]
fn errors_name_the_problem() {
    let out = eloffice(&[], Some(b"not an office file"));
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a Word, Excel or PowerPoint file"));
    for args in [
        &["--max-rows", "0"][..],
        &["--format", "pdf"],
        &["--nope"],
        &["a", "b"],
    ] {
        let out = eloffice(args, None);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}
