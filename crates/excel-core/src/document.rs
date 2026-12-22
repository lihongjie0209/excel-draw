use crate::{IrEnvelope, codec, format_a1_cell_reference, format_a1_range, parse_a1_range};
use anyhow::Result;
use serde_json::{Value, json};

type Area = (u32, u16, u32, u16);
pub(crate) struct Position {
    pub col: u16,
    pub bottom: u32,
    pub right: u16,
    pub merged: bool,
}

/// Coordinates are zero-based internally. Spans and arrays have already been
/// validated against the spreadsheet limits by IrEnvelope::validate.
pub(crate) fn positions<'a>(
    cells: &'a [Value],
    row: u32,
    occupied: &'a mut Vec<Area>,
) -> impl Iterator<Item = Position> + 'a {
    occupied.retain(|r| r.2 >= row);
    let mut col = 0u16;
    cells.iter().map(move |cell| {
        while let Some(area) = occupied
            .iter()
            .find(|a| a.0 <= row && a.1 <= col && col <= a.3)
        {
            col = area.3 + 1;
        }
        let props = &cell["props"];
        let bottom = row
            + u32::try_from(props["rowSpan"].as_u64().unwrap_or(1)).expect("validated row span")
            - 1;
        let right = col
            + u16::try_from(props["columnSpan"].as_u64().unwrap_or(1))
                .expect("validated column span")
            - 1;
        let merged = bottom != row || right != col;
        if merged && bottom > row {
            occupied.push((row, col, bottom, right));
        }
        if let Some(range) = props["arrayFormulaRange"].as_str().and_then(parse_a1_range) {
            occupied.push(range);
        }
        let position = Position {
            col,
            bottom,
            right,
            merged,
        };
        col = right + 1;
        position
    })
}

/// Validated, immutable workbook. Preview and export never execute JSX again.
#[derive(Debug)]
pub struct Document(IrEnvelope, std::sync::OnceLock<Analysis>);
#[derive(Debug)]
pub(crate) struct Analysis {
    pub view: Value,
    pub cache: crate::calculate::Cache,
}
impl Document {
    pub fn from_ir(ir: IrEnvelope) -> Result<Self> {
        ir.validate()?;
        Ok(Self(ir, Default::default()))
    }
    pub fn ir(&self) -> &IrEnvelope {
        &self.0
    }
    pub fn xlsx(&self) -> crate::Result<Vec<u8>> {
        let mut export = self.0.clone();
        let mut sheets = self.analysis(None).view["sheets"]
            .as_array()
            .unwrap()
            .iter();
        for sheet in &mut export.workbook.children {
            if sheet["type"] != "Worksheet" && sheet["type"] != "Chartsheet" {
                continue;
            }
            let page = sheets.next().unwrap();
            let mut rows = page["rows"].as_array().unwrap().iter();
            for row in sheet["children"]
                .as_array_mut()
                .into_iter()
                .flatten()
                .filter(|v| v["type"] == "Row")
            {
                let computed = rows.next().unwrap();
                for (i, cell) in row["children"]
                    .as_array_mut()
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let data = &computed["cells"][i];
                    let p = &mut cell["props"];
                    if let Some(base) = data["baseStyle"].as_object() {
                        if p.is_null() {
                            *p = json!({});
                        }
                        let props = p.as_object_mut().unwrap();
                        props.retain(|k, _| {
                            !crate::validation::FORMAT_PROPERTIES.contains(&k.as_str())
                        });
                        props.extend(base.clone());
                    }
                    if p["formula"].is_string()
                        && !p["arrayFormulaRange"].is_string()
                        && p["dynamicArray"] != true
                        && (data["calculationError"].is_null()
                            || matches!(
                                data["calculationError"].as_str(),
                                Some("#DIV/0!" | "#N/A" | "#NULL!" | "#NUM!" | "#REF!" | "#VALUE!")
                            ))
                        && !data["value"].is_null()
                    {
                        p["formulaResult"] = data["value"].clone();
                    }
                }
            }
        }
        codec::compile(&export)
    }
    pub fn preview(&self) -> Value {
        self.analysis(None).view.clone()
    }
    pub fn snapshot(&self) -> &Value {
        &self.analysis(None).view
    }
    pub(crate) fn analysis(&self, previous: Option<&crate::calculate::Cache>) -> &Analysis {
        self.1.get_or_init(|| {
            let mut view = self.project_grid();
            let cache = crate::calculate::calculate(&mut view, previous);
            for sheet in view["sheets"].as_array_mut().unwrap() {
                crate::layout::layout(sheet);
            }
            Analysis { view, cache }
        })
    }
    fn project_grid(&self) -> Value {
        let mut sheets = Vec::new();
        let mut metadata = Vec::new();
        for sheet in &self.0.workbook.children {
            if sheet["type"] != "Worksheet" && sheet["type"] != "Chartsheet" {
                metadata.push(sheet);
                continue;
            }
            let mut occupied = vec![];
            let mut rows = vec![];
            let mut objects = vec![];
            let mut merges = vec![];
            let (mut height, mut width) = (0, 0);
            for item in sheet["children"].as_array().into_iter().flatten() {
                if item["type"] != "Row" {
                    objects.push(item);
                    continue;
                }
                let row = u32::try_from(rows.len()).expect("validated row count");
                height = height.max(row + 1);
                let children = item["children"].as_array().map_or(&[][..], Vec::as_slice);
                let mut cells = Vec::with_capacity(children.len());
                for (child, pos) in children.iter().zip(positions(children, row, &mut occupied)) {
                    let mut cell = child.clone();
                    cell["address"] = json!(format_a1_cell_reference(row, pos.col));
                    cell["column"] = json!(pos.col + 1);
                    if pos.merged {
                        merges.push(format_a1_range((row, pos.col, pos.bottom, pos.right)));
                    }
                    let (_, _, bottom, right) = child["props"]["arrayFormulaRange"]
                        .as_str()
                        .and_then(parse_a1_range)
                        .unwrap_or((row, pos.col, pos.bottom, pos.right));
                    height = height.max(bottom + 1);
                    width = width.max(right + 1);
                    cells.push(cell);
                }
                rows.push(json!({"index":row+1,"source":item["source"],"props":item["props"],"cells":cells}));
            }
            sheets.push(json!({"type":sheet["type"],"name":sheet["props"]["name"],"props":sheet["props"],"source":sheet["source"],"rows":rows,"objects":objects,"merges":merges,"rowCount":height,"columnCount":width}));
        }
        json!({"version":1,"props":self.0.workbook.props,"metadata":metadata,"sheets":sheets})
    }
}
