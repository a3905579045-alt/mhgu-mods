//! Stable paths for equipment feature details and before/after comparisons.
pub mod tree;

use alloc::{
    collections::BTreeSet,
    format,
    string::{String, ToString},
    vec::Vec,
};
use serde_json::{Map, Value};

/// Keep values separate until the caller chooses a one-line or column layout.
pub enum Row {
    Text(String),
    Change {
        label: String,
        before: String,
        after: String,
    },
}

impl Row {
    pub fn change(label: impl Into<String>, before: impl ToString, after: impl ToString) -> Self {
        Self::Change {
            label: label.into(),
            before: before.to_string(),
            after: after.to_string(),
        }
    }
}

impl core::fmt::Display for Row {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Row::Text(text) => f.write_str(text),
            Row::Change {
                label,
                before,
                after,
            } => write!(f, "{label} {before} → {after}"),
        }
    }
}

/// The callbacks receive the original key segments, including array indices.
pub fn rows(
    data: &Value,
    before: Option<&Value>,
    label: impl Fn(&[&str]) -> String,
    display: impl Fn(&[&str], String) -> String,
) -> Vec<Row> {
    let mut ctx = Ctx {
        display: &display,
        diff: before.is_some(),
        label: &label,
        path: Vec::new(),
        out: Vec::new(),
    };
    ctx.walk(Some(data), before);
    ctx.out
}

struct Ctx<'a, F, D> {
    display: &'a D,
    diff: bool,
    label: &'a F,
    path: Vec<String>,
    out: Vec<Row>,
}

impl<F: Fn(&[&str]) -> String, D: Fn(&[&str], String) -> String> Ctx<'_, F, D> {
    fn walk(&mut self, new: Option<&Value>, old: Option<&Value>) {
        match (new, old) {
            (Some(Value::Object(n)), Some(Value::Object(o))) => self.walk_obj(Some(n), Some(o)),
            (Some(Value::Object(n)), None | Some(Value::Null)) => self.walk_obj(Some(n), None),
            (None | Some(Value::Null), Some(Value::Object(o))) => self.walk_obj(None, Some(o)),
            (Some(Value::Array(n)), Some(Value::Array(o))) => self.walk_arr(Some(n), Some(o)),
            (Some(Value::Array(n)), None | Some(Value::Null)) => self.walk_arr(Some(n), None),
            (None | Some(Value::Null), Some(Value::Array(o))) => self.walk_arr(None, Some(o)),
            (n @ Some(Value::Object(_) | Value::Array(_)), o @ Some(_))
            | (n @ Some(_), o @ Some(Value::Object(_) | Value::Array(_))) => {
                self.walk(None, o);
                self.walk(n, None);
            }
            (n, o) => self.emit(scalar(n), scalar(o)),
        }
    }

    fn walk_obj(&mut self, new: Option<&Map<String, Value>>, old: Option<&Map<String, Value>>) {
        let keys: BTreeSet<&str> = new
            .into_iter()
            .chain(old)
            .flat_map(|m| m.keys().map(String::as_str))
            .collect();
        for k in keys {
            self.path.push(String::from(k));
            self.walk(new.and_then(|m| m.get(k)), old.and_then(|m| m.get(k)));
            self.path.pop();
        }
    }

    fn walk_arr(&mut self, new: Option<&Vec<Value>>, old: Option<&Vec<Value>>) {
        for i in 0..new.map_or(0, Vec::len).max(old.map_or(0, Vec::len)) {
            self.path.push(i.to_string());
            self.walk(new.and_then(|a| a.get(i)), old.and_then(|a| a.get(i)));
            self.path.pop();
        }
    }

    fn emit(&mut self, new: Option<String>, old: Option<String>) {
        if self.diff && new == old {
            return;
        }
        let segs: Vec<&str> = self.path.iter().map(String::as_str).collect();
        let name = (self.label)(&segs);
        if name.is_empty() {
            return;
        }
        let show = |v: Option<String>| {
            v.map(|x| (self.display)(&segs, x))
                .unwrap_or_else(|| "—".into())
        };
        let row = if self.diff {
            Row::Change {
                label: name,
                before: show(old),
                after: show(new),
            }
        } else if let Some(v) = new {
            Row::Text(format!("{name} {}", (self.display)(&segs, v)))
        } else {
            return;
        };
        self.out.push(row);
    }
}

fn scalar(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Bool(b) => Some(String::from(if *b { "开" } else { "关" })),
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use serde_json::json;

    #[test]
    fn detail_scalars_keep_keys_and_skip() {
        let data = json!({"b": false, "a": 0, "c": "", "d": null, "skip": 9, "x/y~z": true, "arr": [{"v": "甲"}, {"v": 2}]});
        let got = rows(
            &data,
            None,
            |p| {
                if p == ["skip"] {
                    String::new()
                } else {
                    p.join(".")
                }
            },
            |_, value| value,
        );
        assert_eq!(
            got.iter().map(ToString::to_string).collect::<Vec<_>>(),
            vec!["a 0", "arr.0.v 甲", "arr.1.v 2", "b 关", "x/y~z 开",]
        );
    }

    #[test]
    fn diff_nested_changes_add_delete() {
        let old = json!({"a": 5, "same": 1, "del": true, "m": {"k": 0}, "arr": [1, 2]});
        let new =
            json!({"a": 6, "same": 1, "add": 0, "m": {"k": null, "n": false}, "arr": [1, 3, 4]});
        let got = rows(&new, Some(&old), |p| p.join("/"), |_, value| value);
        assert_eq!(
            got.iter().map(ToString::to_string).collect::<Vec<_>>(),
            vec![
                "a 5 → 6",
                "add — → 0",
                "arr/1 2 → 3",
                "arr/2 — → 4",
                "del 开 → —",
                "m/k 0 → —",
                "m/n — → 关",
            ]
        );
    }
}
