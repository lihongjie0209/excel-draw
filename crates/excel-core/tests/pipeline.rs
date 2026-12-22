use anyhow::Result;
use calamine::{Data, Reader, Xlsx};
use excel_draw_core::{Project, reverse};
use serde_json::{Value, json};
use std::{fs, io::Cursor, path::Path};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

#[test]
fn sheet_coordinates_and_origin_match_native_file() -> Result<()> {
    let p = Project::open(root())?;
    let doc = p.compile("tests/fixtures/merged-cells.tsx", &Value::Null)?;
    let preview = doc.preview();
    let s = &preview["sheets"][0];
    assert_eq!(s["merges"], json!(["A1:B2"]));
    let cell = &s["rows"][1]["cells"][0];
    assert_eq!(cell["address"], "C2");
    assert_eq!(cell["source"]["file"], "tests/fixtures/merged-cells.tsx");
    assert_eq!(cell["source"]["line"], 14);
    let mut xlsx = Xlsx::new(Cursor::new(doc.xlsx()?))?;
    assert_eq!(
        xlsx.worksheet_range("Merged cells")?.get_value((1, 2)),
        Some(&Data::Float(125.0))
    );
    Ok(())
}

#[test]
fn buffers_data_and_components_are_reactive_but_snapshots_are_immutable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    fs::write(
        path.join("entry.tsx"),
        r#"import {Workbook,Worksheet,Row} from "@excel-draw/core";
    import {Item} from "./component";
    export default async (n:number) => <Workbook><Worksheet name="Result"><Row><Item n={n}/></Row></Worksheet></Workbook>"#,
    )?;
    let component =
        r#"import {Cell} from "@excel-draw/core"; export const Item=({n})=><Cell value={n*2}/>"#;
    fs::write(path.join("component.tsx"), component)?;
    let mut p = Project::open(path)?;
    let first = p.compile("entry.tsx", &json!(4))?;
    p.set_buffer("component.tsx", Some(component.replace("n*2", "n*3")))?;
    let second = p.compile("entry.tsx", &json!(5))?;
    let value = |doc: &excel_draw_core::Document| {
        doc.preview()["sheets"][0]["rows"][0]["cells"][0]["props"]["value"].clone()
    };
    assert_eq!(value(&second), 15);
    assert_eq!(value(&first), 8);
    p.set_buffer("component.tsx", None)?;
    assert_eq!(value(&p.compile("entry.tsx", &json!(5))?), 10);
    assert_eq!(fs::read_to_string(path.join("component.tsx"))?, component);
    Ok(())
}

#[test]
fn workspace_rejects_parent_import() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("project");
    fs::create_dir(&root)?;
    fs::write(dir.path().join("other.ts"), "export default 1")?;
    fs::write(root.join("entry.ts"), "export {default} from '../other'")?;
    let e = Project::open(root)?
        .compile("entry.ts", &Value::Null)
        .unwrap_err();
    assert!(e.to_string().contains("outside workspace"), "{e}");
    Ok(())
}

#[test]
fn native_chart_and_chinese_sheet_names_roundtrip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("sales.xlsx");
    let doc = Project::open(root())?.compile("examples/report.tsx", &Value::Null)?;
    fs::write(&file, doc.xlsx()?)?;
    let code = reverse(&file)?;
    assert!(code.contains("<Chart "));
    fs::write(dir.path().join("copy.tsx"), code)?;
    let copy = Project::open(dir.path())?.compile("copy.tsx", &Value::Null)?;
    let mut wb = Xlsx::new(Cursor::new(copy.xlsx()?))?;
    assert_eq!(wb.sheet_names(), ["概览", "明细"]);
    assert_eq!(
        wb.worksheet_range("概览")?.get_value((2, 9)),
        Some(&Data::Float(354600.0))
    );
    assert_eq!(
        wb.worksheet_formula("明细")?.get_value((8, 4)).unwrap(),
        "SUM(E3:E8)"
    );
    Ok(())
}

#[test]
fn reference_workbooks() -> Result<()> {
    let p = Project::open(root().join("tests/fixtures"))?;
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("book.xlsx");
    let copy = temp.path().join("copy.tsx");
    let mut count = 0;
    for item in fs::read_dir(root().join("tests/fixtures"))? {
        let entry = item?.path();
        if entry.extension().is_none_or(|s| s != "tsx") {
            continue;
        }
        let doc = p.compile(&entry, &Value::Null)?;
        fs::write(&path, doc.xlsx()?)?;
        let result = reverse(&path);
        match entry.file_stem().and_then(|s| s.to_str()) {
            Some("secondary-axes") => assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("secondary axis pair")
            ),
            Some("chart-custom-labels") => {
                assert!(result.unwrap_err().to_string().contains("series title"))
            }
            _ => {
                fs::write(&copy, result?)?;
                Project::open(temp.path())?
                    .compile(&copy, &Value::Null)?
                    .xlsx()?;
            }
        }
        count += 1;
    }
    assert!(count >= 105);
    Ok(())
}
