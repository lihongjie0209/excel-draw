//! Only reuse results for scalar formulas with statically known precedents.
//! Unknown names, volatile functions and dynamic references force evaluation.
use ironcalc_base::{
    Model,
    cell::CellValue,
    expressions::{lexer::util::get_tokens, token::TokenType},
    types::CellType,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Key(u32, i32, i32);
#[derive(Debug, Clone, PartialEq)]
enum Input {
    Literal(Value),
    Formula(String),
    Error(String),
}
#[derive(Default, Debug)]
pub(crate) struct Cache {
    sheets: Vec<String>,
    dynamic: bool,
    inputs: BTreeMap<Key, Input>,
    answers: BTreeMap<Key, (Value, Option<String>)>,
}
fn input(cell: &Value) -> Input {
    let p = &cell["props"];
    if let Some(f) = p["formula"].as_str() {
        return Input::Formula(f.strip_prefix('=').unwrap_or(f).into());
    }
    if let Some(e) = p["error"].as_str() {
        return Input::Error(e.into());
    }
    if let Some(d) = p["date"].as_str() {
        return match rust_xlsxwriter::ExcelDateTime::parse_from_str(d) {
            Ok(date) => Input::Literal(json!(date.to_excel())),
            Err(_) => Input::Error("#VALUE!".into()),
        };
    }
    let children = &cell["children"];
    let value = if p.get("value").is_some() {
        p["value"].clone()
    } else if children[0]["type"] == "TextRun" {
        Value::String(
            children
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|run| run["children"][0].as_str())
                .collect(),
        )
    } else {
        children[0].clone()
    };
    Input::Literal(value)
}
fn key(sheet: usize, row: usize, cell: &Value) -> Key {
    Key(
        sheet as u32,
        row as i32 + 1,
        cell["column"].as_i64().unwrap() as i32,
    )
}

impl Cache {
    fn dirty(&self, old: Option<&Self>) -> BTreeSet<Key> {
        let Some(old) =
            old.filter(|prev| !prev.dynamic && !self.dynamic && prev.sheets == self.sheets)
        else {
            return self.inputs.keys().copied().collect();
        };
        let mut changed = BTreeSet::new();
        let mut ranges = Vec::new();
        let mut users: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
        let names: BTreeMap<_, _> = self
            .sheets
            .iter()
            .enumerate()
            .map(|(i, n)| (n.to_lowercase(), i as u32))
            .collect();
        for (&k, v) in &self.inputs {
            if old.inputs.get(&k) != Some(v) {
                changed.insert(k);
            }
            let Input::Formula(f) = v else { continue };
            if !matches!(old.answers.get(&k), Some((_, None))) {
                changed.insert(k);
            }
            let tokens = get_tokens(f);
            for (i, t) in tokens.iter().enumerate() {
                let lookup = |name: &Option<String>| {
                    name.as_ref()
                        .map_or(Some(k.0), |s| names.get(&s.to_lowercase()).copied())
                };
                match &t.token {
                    TokenType::Reference {
                        sheet, row, column, ..
                    } => {
                        if let Some(s) = lookup(sheet) {
                            users.entry(Key(s, *row, *column)).or_default().push(k);
                        } else {
                            changed.insert(k);
                        }
                    }
                    TokenType::Range { sheet, left, right } => {
                        let Some(s) = lookup(sheet) else {
                            changed.insert(k);
                            continue;
                        };
                        ranges.push((
                            s,
                            left.row.min(right.row)..=left.row.max(right.row),
                            left.column.min(right.column)..=left.column.max(right.column),
                            k,
                        ));
                    }
                    TokenType::Ident(name)
                        if matches!(
                            tokens.get(i + 1).map(|t| &t.token),
                            Some(TokenType::LeftParenthesis)
                        ) && matches!(
                            name.to_ascii_uppercase().as_str(),
                            "SUM"
                                | "MIN"
                                | "MAX"
                                | "AVERAGE"
                                | "COUNT"
                                | "COUNTA"
                                | "IF"
                                | "IFERROR"
                                | "ROUND"
                                | "ABS"
                                | "AND"
                                | "OR"
                                | "NOT"
                                | "SUMIF"
                                | "SUMIFS"
                                | "COUNTIF"
                                | "COUNTIFS"
                                | "CONCAT"
                                | "VLOOKUP"
                                | "INDEX"
                                | "MATCH"
                        ) => {}
                    TokenType::Ident(_)
                    | TokenType::Spill
                    | TokenType::Colon
                    | TokenType::Illegal(_)
                    | TokenType::StructuredReference { .. }
                    | TokenType::Bang => {
                        changed.insert(k);
                    }
                    _ => {}
                }
            }
        }
        changed.extend(old.inputs.keys().filter(|k| !self.inputs.contains_key(k)));
        let mut queue = VecDeque::from_iter(changed.iter().copied());
        while let Some(k) = queue.pop_front() {
            ranges.retain(|(sheet, rows, columns, dependent)| {
                if changed.contains(dependent) {
                    return false;
                }
                if *sheet == k.0 && rows.contains(&k.1) && columns.contains(&k.2) {
                    changed.insert(*dependent);
                    queue.push_back(*dependent);
                    return false;
                }
                true
            });
            for &other in users.get(&k).into_iter().flatten() {
                if changed.insert(other) {
                    queue.push_back(other);
                }
            }
        }
        changed
    }

    fn evaluate(&mut self, dirty: &BTreeSet<Key>, book: &Value) -> Result<(), String> {
        let mut model = Model::new_empty("Excel Draw", "en", "UTC", "en")?;
        if self.sheets[0] != "Sheet1" {
            model.rename_sheet_by_index(0, &self.sheets[0])?;
        }
        for name in self.sheets.iter().skip(1) {
            model.add_sheet(name)?;
        }
        for (scope, items) in std::iter::once((None, &book["metadata"])).chain(
            book["sheets"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(i, s)| (Some(i as u32), &s["objects"])),
        ) {
            for item in items
                .as_array()
                .into_iter()
                .flatten()
                .filter(|o| o["type"] == "DefinedName")
            {
                let props = &item["props"];
                model.new_defined_name(
                    props["name"].as_str().unwrap(),
                    scope,
                    props["formula"].as_str().unwrap().trim_start_matches('='),
                )?;
            }
        }
        for (&k @ Key(s, r, c), v) in &self.inputs {
            let value = match v {
                Input::Formula(f) if dirty.contains(&k) => {
                    model.update_cell_with_formula(s, r, c, format!("={f}"))?;
                    continue;
                }
                Input::Formula(_) => &self.answers[&k].0,
                Input::Literal(value) => value,
                Input::Error(e) => {
                    model.set_user_input(s, r, c, e.clone())?;
                    continue;
                }
            };
            match value {
                Value::Number(n) => model.update_cell_with_number(s, r, c, n.as_f64().unwrap())?,
                Value::String(t) => model.update_cell_with_text(s, r, c, t)?,
                Value::Bool(b) => model.update_cell_with_bool(s, r, c, *b)?,
                _ => {}
            }
        }
        model.evaluate();
        for (&k @ Key(s, r, c), v) in &self.inputs {
            if !matches!(v, Input::Formula(_)) || !dirty.contains(&k) {
                continue;
            }
            let result = match model.get_cell_value_by_index(s, r, c)? {
                CellValue::None => Value::Null,
                CellValue::Number(n) => json!(n),
                CellValue::Boolean(b) => json!(b),
                CellValue::String(t) => json!(t),
            };
            let error = matches!(model.get_cell_type(s, r, c)?, CellType::ErrorValue)
                .then(|| result.as_str().unwrap_or("#VALUE!").to_string());
            self.answers.insert(k, (result, error));
        }
        Ok(())
    }
}

pub(crate) fn calculate(book: &mut Value, previous: Option<&Cache>) -> Cache {
    let mut next = Cache::default();

    for (s, sheet) in book["sheets"].as_array().unwrap().iter().enumerate() {
        next.sheets.push(sheet["name"].as_str().unwrap().to_owned());
        for (r, row) in sheet["rows"].as_array().unwrap().iter().enumerate() {
            for cell in row["cells"].as_array().unwrap() {
                next.dynamic |= cell["props"]["dynamicArray"] == true
                    || cell["props"]["arrayFormulaRange"].is_string();
                next.inputs.insert(key(s, r, cell), input(cell));
            }
        }
    }
    let dirty = next.dirty(previous);
    let mut count = 0;
    for (&k, v) in &next.inputs {
        if matches!(v, Input::Formula(_)) {
            if dirty.contains(&k) {
                count += 1;
            } else {
                next.answers
                    .insert(k, previous.unwrap().answers[&k].clone());
            }
        }
    }
    let mut diagnostics = Vec::new();
    if count > 0
        && let Err(message) = next.evaluate(&dirty, book)
    {
        diagnostics.push(json!({"rule":"calculation-unavailable","message":message}));
    }
    for (s, sheet) in book["sheets"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        for (r, row) in sheet["rows"].as_array_mut().unwrap().iter_mut().enumerate() {
            for cell in row["cells"].as_array_mut().unwrap() {
                let k = key(s, r, cell);
                let v = match &next.inputs[&k] {
                    Input::Literal(v) => v.clone(),
                    Input::Error(e) => json!(e),
                    Input::Formula(_) => {
                        let (v, error) = match next.answers.get(&k) {
                            Some((v, None)) => (v.clone(), None),
                            Some((_, Some(e))) => (json!(e), Some(e.as_str())),
                            None => (Value::Null, Some("unavailable")),
                        };
                        if let Some(e) = error {
                            cell["calculationError"] = json!(e);
                            diagnostics.push(json!({"rule":"formula-error","sheet":next.sheets[s],"address":cell["address"],"message":e,"source":cell["source"]}));
                        }
                        v
                    }
                };
                cell["value"] = v;
            }
        }
    }
    book["diagnostics"] = json!(diagnostics);
    book["calculation"] =
        json!({"evaluated":count,"reused":next.answers.len().saturating_sub(count)});
    next
}
