use crate::Document;
use serde_json::{Value, json};

/// One live editor. New documents are compiled before replacing a valid revision.
#[derive(Default)]
pub struct Session {
    current: Option<Document>,
    revision: u64,
}
impl Session {
    pub fn current(&self) -> Option<&Document> {
        self.current.as_ref()
    }
    pub fn update(&mut self, doc: Document) -> Value {
        let previous = self.current.as_ref().map(|d| d.analysis(None));
        let state = doc.analysis(previous.map(|s| &s.cache));
        let view = &state.view;
        let before = previous.map(|s| &s.view);
        let base = self.revision;
        self.revision += 1;
        let mut patch = json!({"base":base,"revision":self.revision,"calculation":view["calculation"],"diagnostics":view["diagnostics"]});
        let names = |v: &Value| {
            v["sheets"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["name"].clone())
                .collect::<Vec<_>>()
        };
        if let Some(old) = before.filter(|old| {
            names(old) == names(view)
                && old["metadata"] == view["metadata"]
                && old["props"] == view["props"]
        }) {
            let mut changes = vec![];
            for (i, sheet) in view["sheets"].as_array().unwrap().iter().enumerate() {
                let prior = &old["sheets"][i];
                if prior == sheet {
                    continue;
                }
                if sheet
                    .as_object()
                    .unwrap()
                    .iter()
                    .any(|(key, v)| key != "rows" && v != &prior[key])
                {
                    changes.push(json!({"index":i,"replace":sheet}));
                } else {
                    let mut rows = vec![];
                    for (r, row) in sheet["rows"].as_array().unwrap().iter().enumerate() {
                        if row != &prior["rows"][r] {
                            rows.push(row);
                        }
                    }
                    changes.push(json!({"index":i,"rows":rows,"length":sheet["rows"].as_array().unwrap().len()}));
                }
            }
            patch["changes"] = Value::Array(changes);
        } else {
            patch["reset"] = view.clone();
        }
        self.current = Some(doc);
        patch
    }
}
