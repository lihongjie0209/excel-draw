//! Physical grid coordinates in CSS pixels at 96 dpi.
use crate::{column_width_to_pixels, parse_a1_range, validation::FORMAT_PROPERTIES};
use serde_json::{Map, Value, json};

fn overlay(style: &mut Map<String, Value>, props: &Value) {
    if let Some(p) = props.as_object() {
        for (name, v) in p {
            if FORMAT_PROPERTIES.contains(&name.as_str()) {
                style.insert(name.clone(), v.clone());
            }
        }
    }
}
fn conditional(rule: &Value, value: &Value, r: usize, c: usize) -> bool {
    if rule["type"] != "cellIs" {
        return false;
    }
    let Some((a, b, d, e)) = rule["range"].as_str().and_then(parse_a1_range) else {
        return false;
    };
    if !(a as usize..=d as usize).contains(&r) || !(b as usize..=e as usize).contains(&c) {
        return false;
    }
    let num = |key: &str| rule[key].as_str()?.parse::<f64>().ok();
    let (Some(n), Some(lower)) = (value.as_f64(), num("formula1")) else {
        return false;
    };
    match rule["operator"].as_str().unwrap_or_default() {
        "equal" => n == lower,
        "notEqual" => n != lower,
        "greaterThan" => n > lower,
        "lessThan" => n < lower,
        "greaterThanOrEqual" => n >= lower,
        "lessThanOrEqual" => n <= lower,
        "between" => num("formula2").is_some_and(|hi| n >= lower && n <= hi),
        "notBetween" => num("formula2").is_some_and(|hi| n < lower || n > hi),
        _ => false,
    }
}
fn display(value: &Value, format: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string().to_uppercase(),
        Value::Number(n) => {
            let result = ironcalc_base::number_format::format_number(
                n.as_f64().unwrap(),
                format.as_str().unwrap_or("General"),
                "en",
            );
            if result.error.is_none() {
                result.text
            } else {
                n.to_string()
            }
        }
        _ => value.to_string(),
    }
}
fn offsets(sizes: &[u64]) -> Vec<u64> {
    let mut v = vec![0];
    for size in sizes {
        v.push(v.last().unwrap() + size);
    }
    v
}
fn index(p: &Value, key: &str) -> usize {
    p[key].as_u64().unwrap_or(1) as usize
}
fn max_column(p: &Value) -> usize {
    p["max"]
        .as_u64()
        .map_or_else(|| index(p, "min"), |v| v as usize)
}
fn base_style(column: &Value, row: &Value, cell: &Value) -> Map<String, Value> {
    let mut style = Map::new();
    for source in [column, row, cell] {
        if source.get("fillColor").is_some() {
            for key in ["fillPattern", "fillForegroundColor", "fillBackgroundColor"] {
                style.remove(key);
            }
        }
        if source.get("fillPattern").is_some() {
            style.remove("fillColor");
        }
        overlay(&mut style, source);
    }
    style
}
pub(crate) fn layout(sheet: &mut Value) {
    let props = &sheet["props"];
    let mut count = sheet["columnCount"].as_u64().unwrap() as usize;
    let mut rules = vec![];
    let mut columns = vec![];
    for item in sheet["objects"].as_array().unwrap() {
        let p = &item["props"];
        match item["type"].as_str() {
            Some("Column") => {
                count = count.max(max_column(p));
                columns.push(p.clone());
            }
            Some("ConditionalFormat") => rules.push(p.clone()),
            _ => {}
        }
    }
    let auto = props["autoFit"] == true;
    let mut widths = vec![props["defaultColumnWidthPixels"].as_u64().unwrap_or(64); count];
    let mut styles = vec![Value::Null; count];
    let mut heights = vec![
        props["defaultRowHeightPixels"].as_u64().unwrap_or(20);
        sheet["rowCount"].as_u64().unwrap() as usize
    ];
    for p in columns {
        for i in index(&p, "min") - 1..max_column(&p) {
            widths[i] = if p["hidden"] == true {
                0
            } else {
                p["autoFitWidthPixels"]
                    .as_u64()
                    .or_else(|| p["widthPixels"].as_u64())
                    .or_else(|| {
                        p["width"]
                            .as_f64()
                            .and_then(column_width_to_pixels)
                            .map(u64::from)
                    })
                    .unwrap_or(widths[i])
            };
            styles[i] = p.clone();
        }
    }
    let rows = sheet["rows"].as_array_mut().unwrap();
    for (r, row) in rows.iter_mut().enumerate() {
        let rp = row["props"].clone();
        if rp["hidden"] == true {
            heights[r] = 0;
        } else if let Some(pt) = rp["height"].as_f64() {
            heights[r] = (pt * 96. / 72.).round() as u64;
        }
        for cell in row["cells"].as_array_mut().unwrap() {
            let c = index(cell, "column") - 1;
            let mut style = base_style(&styles[c], &rp, &cell["props"]);
            if styles[c].is_object() || rp.as_object().is_some_and(|obj| !obj.is_empty()) {
                let mut explicit = Map::new();
                overlay(&mut explicit, &cell["props"]);
                if explicit != style {
                    cell["baseStyle"] = json!(style);
                }
            }
            if let Some(date) = cell["props"]["date"].as_str() {
                style
                    .entry("numberFormat")
                    .or_insert(json!(if date.contains('T') {
                        if date.contains('.') {
                            "yyyy-mm-dd hh:mm:ss.000"
                        } else {
                            "yyyy-mm-dd hh:mm:ss"
                        }
                    } else {
                        "yyyy-mm-dd"
                    }));
            }
            let mut matched = vec![];
            for rule in &rules {
                if conditional(rule, &cell["value"], r, c) {
                    matched.push(rule);
                    if rule["stopIfTrue"] == true {
                        break;
                    }
                }
            }
            for rule in matched.into_iter().rev() {
                overlay(&mut style, rule);
            }
            let align = match cell["value"] {
                Value::Number(_) => "right",
                Value::Bool(_) => "center",
                _ => "left",
            };
            style.entry("horizontalAlign").or_insert(json!(align));
            style.entry("verticalAlign").or_insert(json!("bottom"));
            let text = display(
                &cell["value"],
                style.get("numberFormat").unwrap_or(&Value::Null),
            );
            if auto && widths[c] > 0 && index(&cell["props"], "columnSpan") == 1 {
                widths[c] =
                    widths[c].max(u64::from(rust_xlsxwriter::cell_autofit_width(&text)).min(1790));
            }
            cell["display"] = json!(text);
            cell["style"] = Value::Object(style);
        }
    }
    let xs = offsets(&widths);
    let ys = offsets(&heights);
    for (r, row) in rows.iter_mut().enumerate() {
        for cell in row["cells"].as_array_mut().unwrap() {
            let c = index(cell, "column") - 1;
            let right = c + index(&cell["props"], "columnSpan");
            let end = r + index(&cell["props"], "rowSpan");
            cell["rect"] =
                json!({"x":xs[c],"y":ys[r],"width":xs[right]-xs[c],"height":ys[end]-ys[r]});
        }
    }
    sheet["grid"] = json!({"width":xs.last(),"height":ys.last(),"columnWidths":widths,"rowHeights":heights,"freezeRows":sheet["props"]["freezeRows"].as_u64().unwrap_or(0),"freezeColumns":sheet["props"]["freezeColumns"].as_u64().unwrap_or(0)});
}
