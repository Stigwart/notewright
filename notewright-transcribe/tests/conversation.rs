//! The helper's side of the conversation where no model is needed.

use std::io::Write;
use std::process::{Command, Stdio};

fn helper() -> Command {
    Command::new(env!("CARGO_BIN_EXE_notewright-transcribe"))
}

#[test]
fn without_a_model_argument_it_explains_and_exits_1() {
    let output = helper().output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let line: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(line["ready"], false);
    assert!(line["error"].as_str().unwrap().starts_with("Usage:"));
}

#[test]
fn a_file_that_is_not_a_model_is_reported_on_standard_output() {
    let mut file = std::env::temp_dir();
    file.push(format!(
        "notewright-transcribe-test-{}.gguf",
        std::process::id()
    ));
    std::fs::File::create(&file)
        .unwrap()
        .write_all(b"not a model")
        .unwrap();
    let output = helper()
        .arg("--model")
        .arg(&file)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&file);
    assert_eq!(output.status.code(), Some(1));
    let line: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(line["ready"], false);
    assert!(line["error"]
        .as_str()
        .unwrap()
        .contains("Could not load the model"));
}
