use anyhow::Result;
use calamine::{Data, Reader, Xlsx};
use excel_draw_core::{Document, Project, Session};
use serde_json::{Value, json};
use std::{fs, io::Cursor, path::Path};
fn compile(body: &str) -> Result<Document> {
    let dir = tempfile::tempdir()?;
    fs::write(
        dir.path().join("a.tsx"),
        format!(
            r#"import {{Workbook,Worksheet,Row,Cell,Column,ConditionalFormat}} from "@excel-draw/core";
    export default <Workbook>{body}</Workbook>"#
        ),
    )?;
    Project::open(dir.path())?.compile("a.tsx", &Value::Null)
}

#[test]
fn calculated_export_and_transitive_invalidation() -> Result<()> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let p = Project::open(&path)?;
    let mut data: Value = serde_json::from_slice(&fs::read(path.join("sales.json"))?)?;
    let mut session = Session::default();
    let first = session.update(p.compile("report.tsx", &data)?);
    assert_eq!(first["calculation"]["evaluated"], 14);
    assert_eq!(
        first["reset"]["sheets"][0]["rows"][2]["cells"][4]["display"],
        "354,600.00"
    );
    data[0]["actual"] = json!(126805);
    let delta = session.update(p.compile("report.tsx", &data)?);
    assert_eq!(
        delta["calculation"],
        json!({"evaluated":5,"reused":9}),
        "{delta}"
    );
    assert_eq!(delta["changes"][0]["rows"][0]["index"], 3);
    assert_eq!(delta["changes"][1]["rows"].as_array().unwrap().len(), 2);
    let doc = session.current().unwrap();
    let mut wb = Xlsx::new(Cursor::new(doc.xlsx()?))?;
    assert_eq!(
        wb.worksheet_range("概览")?.get_value((2, 9)),
        Some(&Data::Float(354605.0))
    );
    assert_eq!(
        doc.snapshot()["sheets"],
        p.compile("report.tsx", &data)?.snapshot()["sheets"]
    );
    let same = session.update(p.compile("report.tsx", &data)?);
    assert_eq!(same["changes"], json!([]));
    assert_eq!(same["calculation"]["evaluated"], 0);
    Ok(())
}

#[test]
fn styles_hidden_geometry_and_conditional_format() -> Result<()> {
    let doc = compile(
        r##"<Worksheet name="明细" freezeRows={1}>
    <Column min={1} max={1} widthPixels={120} fontColor="#112233"/>
    <Column min={2} max={2} widthPixels={90} hidden/>
    <ConditionalFormat type="cellIs" range="A1:A2" operator="greaterThan" formula1="50" fillColor="#FEDCAB"/>
    <Row height={30} bold><Cell columnSpan={2} horizontalAlign="center">标题</Cell></Row>
    <Row><Cell formula="=ROUND(150/2,0)" numberFormat="0.00"/><Cell value={2}/><Cell formula="=IF(A2>0,B2/A2,0)" numberFormat="0.0%"/></Row>
    </Worksheet>"##,
    )?;
    let s = &doc.snapshot()["sheets"][0];
    let a = &s["rows"][0]["cells"][0];
    assert_eq!(a["style"]["fontColor"], "#112233");
    assert_eq!(a["style"]["bold"], true);
    assert_eq!(a["rect"], json!({"x":0,"y":0,"width":120,"height":40}));
    let cells = &s["rows"][1]["cells"];
    assert_eq!(cells[0]["display"], "75.00");
    assert_eq!(cells[0]["style"]["fillColor"], "#FEDCAB");
    assert_eq!(cells[2]["display"], "2.7%");
    assert_eq!(cells[2]["rect"]["x"], 120);
    assert_eq!(s["grid"]["freezeRows"], 1);
    doc.xlsx()?;
    Ok(())
}

#[test]
fn errors_and_literal_text_are_distinct() -> Result<()> {
    let doc = compile(
        r#"<Worksheet name="Data"><Row><Cell formula="=A1"/><Cell formula="=1/0"/><Cell value="=1+1"/><Cell formula="=IFERROR(B1,123)"/></Row></Worksheet>"#,
    )?;
    let snap = doc.snapshot();
    let cells = &snap["sheets"][0]["rows"][0]["cells"];
    assert_eq!(cells[0]["calculationError"], "#CIRC!");
    assert_eq!(cells[1]["calculationError"], "#DIV/0!");
    assert_eq!(cells[2]["value"], "=1+1");
    assert_eq!(cells[3]["display"], "123");
    assert_eq!(snap["diagnostics"].as_array().unwrap().len(), 2);
    Ok(())
}

#[test]
fn ranges_handle_removed_cells_and_reordered_sheets() -> Result<()> {
    let source = |rows: &str| {
        compile(&format!(
            r#"<Worksheet name="汇总"><Row><Cell formula="=SUM('记录'!$A$1:$A$8)"/><Cell formula="=A1*2"/></Row></Worksheet><Worksheet name="记录">{rows}</Worksheet>"#
        ))
    };
    let mut session = Session::default();
    session.update(source(
        "<Row><Cell value={7}/></Row><Row><Cell value={10}/></Row>",
    )?);
    let patch = session.update(source("<Row><Cell value={7}/></Row>")?);
    assert_eq!(patch["calculation"]["evaluated"], 2);
    assert_eq!(patch["changes"][0]["rows"][0]["cells"][1]["display"], "14");
    assert!(patch["changes"][1]["replace"].is_object());
    let patch = session.update(compile(
        r#"<Worksheet name="记录"><Row><Cell>ok</Cell></Row></Worksheet>"#,
    )?);
    assert!(patch["reset"].is_object());
    assert_eq!(patch["base"], 2);
    Ok(())
}

#[test]
fn formula_cache_is_not_a_source_of_truth() -> Result<()> {
    let doc = compile(
        r#"<Worksheet name="S"><Row><Cell formula="=3*7" formulaResult={99}/><Cell formula="=1/0" formulaResult={10}/><Cell date="2026-02-28"/></Row></Worksheet>"#,
    )?;
    let cells = &doc.snapshot()["sheets"][0]["rows"][0]["cells"];
    assert_eq!(cells[0]["display"], "21");
    assert_eq!(cells[1]["display"], "#DIV/0!");
    assert_eq!(cells[2]["display"], "2026-02-28");
    let mut wb = Xlsx::new(Cursor::new(doc.xlsx()?))?;
    let data = wb.worksheet_range("S")?;
    assert_eq!(data.get_value((0, 0)), Some(&Data::Float(21.0)));
    assert!(matches!(
        data.get_value((0, 1)),
        Some(Data::Error(calamine::CellErrorType::Div0))
    ));
    Ok(())
}
