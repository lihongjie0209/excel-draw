# excel-draw-core

Compile trusted JSX/TSX workbook modules with embedded QuickJS, calculate formulas,
preview sheet layouts and generate native, editable XLSX files. No Node.js or
Office installation is required.

```rust,no_run
use excel_draw_core::Project;
fn main() -> anyhow::Result<()> {
    let project = Project::open(std::path::Path::new("examples"))?;
    let doc = project.compile("report.tsx", &serde_json::Value::Null)?;
    let bytes = doc.xlsx()?;
    assert!(bytes.starts_with(b"PK"));
    Ok(())
}
```

See [examples](https://github.com/lihongjie0209/excel-draw/tree/main/examples)
and the [DSL reference](https://github.com/lihongjie0209/excel-draw/blob/main/docs/dsl.md).
Only execute trusted modules. The script engine is not a process sandbox.

MIT. Workbook conversion includes adaptations of [xlsx-jsx](https://github.com/lihongjie0209/xlsx-jsx/tree/2f31383).
The module loader draws on [SVG Draw](https://github.com/lihongjie0209/svg-draw).
