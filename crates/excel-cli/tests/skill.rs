use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn isolated_skill_workflow() {
    let tmp = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_excel-draw"))
            .current_dir(tmp.path())
            .args(args)
            .output()
            .unwrap()
    };
    let install = ["skill", "install", "skills"];
    assert!(run(&install).status.success());
    assert!(!run(&install).status.success());
    let entry = "skills/excel-draw/assets/report.tsx";
    let check = run(&["check", entry, "--strict"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let report: Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(report["calculation"]["evaluated"], 14);
    assert!(run(&["build", entry, "-o", "book.xlsx"]).status.success());
    fs::write(tmp.path().join("invalid.tsx"),r#"import {Workbook,Worksheet,Row,Cell} from "@excel-draw/core";
    export default <Workbook><Worksheet name="S"><Row><Cell formula="=1/0"/></Row></Worksheet></Workbook>"#).unwrap();
    let bad = run(&["check", "invalid.tsx", "--strict"]);
    assert!(!bad.status.success());
    let report: Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["address"], "A1");
}
