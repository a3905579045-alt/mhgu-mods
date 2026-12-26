use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeatureTemplate {
    pub id: String,
    pub version: u32,
    /// A registered weapon plugin can scope its feature to its own SDK type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered_kind: Option<u16>,
    pub fields: BTreeMap<String, Field>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    pub version: u32,
    pub data: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Optional four-byte tag exported by this top-level integer to the owning weapon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
    #[serde(flatten)]
    pub kind: FieldKind,
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub modifiable: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operations: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldKind {
    Int {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<i64>,
    },
    Float {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    Bool,
    String {
        #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
        reference: Option<String>,
    },
    Enum {
        values: Vec<String>,
    },
    Object {
        fields: BTreeMap<String, Field>,
    },
    Array {
        items: Box<Field>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<usize>,
    },
    Map {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        value: Box<Field>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<usize>,
    },
}

type RefValidator<'a> = &'a mut dyn FnMut(&str, &str) -> bool;

fn is_false(value: &bool) -> bool {
    !*value
}

fn join_path(prefix: &str, segment: &str) -> String {
    if prefix.is_empty() {
        String::from(segment)
    } else {
        format!("{prefix}.{segment}")
    }
}

impl Field {
    pub fn is_leaf(&self) -> bool {
        matches!(
            self.kind,
            FieldKind::Int { .. }
                | FieldKind::Float { .. }
                | FieldKind::Bool
                | FieldKind::String { .. }
                | FieldKind::Enum { .. }
        )
    }

    pub fn allows(&self, operation: &str) -> bool {
        matches!(self.kind, FieldKind::Int { .. } | FieldKind::Float { .. })
            && self.modifiable
            && self.operations.iter().any(|op| op.as_str() == operation)
    }
}

impl FeatureTemplate {
    pub fn validate(&self, feature: &mut Feature) -> Result<(), String> {
        self.validate_inner(feature, None)
    }

    pub fn validate_with_refs<F>(
        &self,
        feature: &mut Feature,
        mut check_ref: F,
    ) -> Result<(), String>
    where
        F: FnMut(&str, &str) -> bool,
    {
        self.validate_inner(feature, Some(&mut check_ref))
    }

    pub fn field(&self, path: &[String]) -> Result<&Field, String> {
        let Some((first, rest)) = path.split_first() else {
            return Err(String::from("field path must not be empty"));
        };

        let mut current = self
            .fields
            .get(first)
            .ok_or_else(|| format!("unknown field '{first}' in feature '{}'", self.id))?;
        let mut walked = first.clone();

        for segment in rest {
            current = match &current.kind {
                FieldKind::Object { fields } => fields
                    .get(segment)
                    .ok_or_else(|| format!("{walked}: unknown field '{segment}'"))?,
                FieldKind::Map { value, .. } => {
                    if segment.is_empty() {
                        return Err(format!("{walked}: map key must not be empty"));
                    }
                    value.as_ref()
                }
                FieldKind::Array { items, .. } => {
                    segment
                        .parse::<usize>()
                        .map_err(|_| format!("{walked}: invalid array index '{segment}'"))?;
                    items.as_ref()
                }
                _ => {
                    return Err(format!(
                        "{walked}: cannot traverse into leaf field with '{segment}'"
                    ));
                }
            };
            walked = join_path(&walked, segment);
        }

        if !current.is_leaf() {
            return Err(format!("{walked}: path does not point to a leaf field"));
        }

        Ok(current)
    }

    fn validate_inner(
        &self,
        feature: &mut Feature,
        mut check_ref: Option<RefValidator<'_>>,
    ) -> Result<(), String> {
        if feature.version != self.version {
            return Err(format!(
                "feature '{}': version mismatch (expected {}, got {})",
                self.id, self.version, feature.version
            ));
        }

        let mut data = feature.data.clone();
        let Some(root) = data.as_object_mut() else {
            return Err(format!("feature '{}': data must be a JSON object", self.id));
        };

        validate_object(&self.fields, root, "", &mut check_ref)?;
        feature.data = data;
        Ok(())
    }
}

fn check_reference(
    ref_kind: &str,
    key: &str,
    path: &str,
    check_ref: &mut Option<RefValidator<'_>>,
) -> Result<(), String> {
    if key.is_empty() {
        return Err(format!(
            "{path}: reference key for '{ref_kind}' must not be empty"
        ));
    }
    if let Some(check) = check_ref.as_deref_mut()
        && !check(ref_kind, key)
    {
        return Err(format!("{path}: unknown {ref_kind} '{key}'"));
    }
    Ok(())
}

fn validate_object(
    fields: &BTreeMap<String, Field>,
    map: &mut Map<String, Value>,
    path: &str,
    check_ref: &mut Option<RefValidator<'_>>,
) -> Result<(), String> {
    for key in map.keys() {
        if !fields.contains_key(key) {
            let field_path = join_path(path, key);
            return Err(format!("{field_path}: unexpected field"));
        }
    }

    for (name, field) in fields {
        let field_path = join_path(path, name);
        if !map.contains_key(name.as_str()) {
            if let Some(default_val) = &field.default {
                map.insert(name.clone(), default_val.clone());
            } else if field.required {
                return Err(format!("{field_path}: missing required field"));
            } else {
                continue;
            }
        }
        if let Some(val) = map.get_mut(name.as_str()) {
            validate_field(field, val, &field_path, check_ref)?;
        }
    }

    Ok(())
}

fn validate_range<T: PartialOrd + core::fmt::Display>(
    path: &str,
    label: &str,
    value: T,
    min: &Option<T>,
    max: &Option<T>,
) -> Result<(), String> {
    if let Some(min) = min
        && value < *min
    {
        return Err(format!("{path}: {label} {value} is less than min {min}"));
    }
    if let Some(max) = max
        && value > *max
    {
        return Err(format!("{path}: {label} {value} is greater than max {max}"));
    }
    Ok(())
}

fn validate_field(
    field: &Field,
    value: &mut Value,
    path: &str,
    check_ref: &mut Option<RefValidator<'_>>,
) -> Result<(), String> {
    match &field.kind {
        FieldKind::Int { min, max } => {
            let Some(v) = value.as_i64() else {
                return Err(format!("{path}: expected integer"));
            };
            validate_range(path, "value", v, min, max)
        }
        FieldKind::Float { min, max } => {
            let Some(v) = value.as_f64() else {
                return Err(format!("{path}: expected number"));
            };
            validate_range(path, "value", v, min, max)
        }
        FieldKind::Bool => {
            if value.is_boolean() {
                Ok(())
            } else {
                Err(format!("{path}: expected boolean"))
            }
        }
        FieldKind::String { reference } => {
            let Some(s) = value.as_str() else {
                return Err(format!("{path}: expected string"));
            };
            if let Some(ref_kind) = reference {
                check_reference(ref_kind, s, path, check_ref)?;
            }
            Ok(())
        }
        FieldKind::Enum { values } => {
            let Some(s) = value.as_str() else {
                return Err(format!("{path}: expected enum string"));
            };
            if values.iter().any(|allowed| allowed.as_str() == s) {
                Ok(())
            } else {
                Err(format!("{path}: invalid enum value '{s}'"))
            }
        }
        FieldKind::Object { fields } => {
            let Some(map) = value.as_object_mut() else {
                return Err(format!("{path}: expected object"));
            };
            validate_object(fields, map, path, check_ref)
        }
        FieldKind::Array { items, min, max } => {
            let Some(arr) = value.as_array_mut() else {
                return Err(format!("{path}: expected array"));
            };
            validate_range(path, "array length", arr.len(), min, max)?;
            for (idx, elem) in arr.iter_mut().enumerate() {
                let elem_path = format!("{path}[{idx}]");
                validate_field(items, elem, &elem_path, check_ref)?;
            }
            Ok(())
        }
        FieldKind::Map {
            key,
            value: value_schema,
            min,
            max,
        } => {
            let Some(map) = value.as_object_mut() else {
                return Err(format!("{path}: expected map object"));
            };
            validate_range(path, "map length", map.len(), min, max)?;
            for (entry_key, entry_val) in map.iter_mut() {
                let entry_path = join_path(path, entry_key);
                if let Some(ref_kind) = key {
                    check_reference(ref_kind, entry_key, &entry_path, check_ref)?;
                }
                validate_field(value_schema, entry_val, &entry_path, check_ref)?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn path(segments: &[&str]) -> Vec<String> {
        segments.iter().map(|s| String::from(*s)).collect()
    }

    fn bowgun_template() -> FeatureTemplate {
        serde_json::from_value(json!({
            "id": "bowgun:ammo",
            "version": 1,
            "fields": {
                "reload_speed": { "type": "int", "required": true, "min": 0, "max": 5 },
                "recoil": { "type": "int", "required": true, "min": 0, "max": 5 },
                "ammo": {
                    "type": "map",
                    "required": true,
                    "key": "ammo_id",
                    "value": {
                        "type": "object",
                        "fields": {
                            "capacity": {
                                "type": "int", "required": true, "min": 1, "max": 99,
                                "modifiable": true, "operations": ["Add", "Override"]
                            },
                            "rapid_fire": { "type": "bool", "default": false },
                            "burst_count": { "type": "int", "min": 1, "default": 1 }
                        }
                    }
                }
            }
        }))
        .unwrap()
    }

    fn rathalos_lbg_feature() -> Feature {
        serde_json::from_value(json!({
            "version": 1,
            "data": {
                "reload_speed": 2,
                "recoil": 1,
                "ammo": {
                    "normal_2": { "capacity": 6, "rapid_fire": true, "burst_count": 3 },
                    "pierce_2": { "capacity": 4 }
                }
            }
        }))
        .unwrap()
    }

    #[test]
    fn bowgun_ammo_defaults_roundtrip_and_refs() {
        let template = bowgun_template();
        let mut feature = rathalos_lbg_feature();

        let template_rt: FeatureTemplate =
            serde_json::from_str(&serde_json::to_string(&template).unwrap()).unwrap();
        assert_eq!(template, template_rt);

        let feature_rt: Feature =
            serde_json::from_str(&serde_json::to_string(&feature).unwrap()).unwrap();
        assert_eq!(feature, feature_rt);

        template.validate(&mut feature).unwrap();
        assert_eq!(feature.data["ammo"]["pierce_2"]["rapid_fire"], json!(false));
        assert_eq!(feature.data["ammo"]["pierce_2"]["burst_count"], json!(1));
        assert_eq!(feature.data["ammo"]["normal_2"]["burst_count"], json!(3));

        let registered = ["normal_2", "pierce_2"];
        template
            .validate_with_refs(&mut feature, |kind, key| {
                kind == "ammo_id" && registered.contains(&key)
            })
            .unwrap();

        let mut bad_ref = rathalos_lbg_feature();
        bad_ref.data["ammo"]
            .as_object_mut()
            .unwrap()
            .insert(String::from("dragon_2"), json!({ "capacity": 2 }));
        let err = template
            .validate_with_refs(&mut bad_ref, |kind, key| {
                kind == "ammo_id" && registered.contains(&key)
            })
            .unwrap_err();
        assert!(err.contains("dragon_2"));
    }

    #[test]
    fn field_lookup_and_permissions() {
        let template = bowgun_template();

        let capacity = template
            .field(&path(&["ammo", "normal_2", "capacity"]))
            .unwrap();
        assert!(capacity.allows("Add"));
        assert!(capacity.allows("Override"));
        assert!(!capacity.allows("Multiply"));

        let rapid_fire = template
            .field(&path(&["ammo", "normal_2", "rapid_fire"]))
            .unwrap();
        assert!(!rapid_fire.allows("Override"));

        let reload_speed = template.field(&path(&["reload_speed"])).unwrap();
        assert!(!reload_speed.allows("Add"));

        assert!(template.field(&[]).is_err());
        assert!(template.field(&path(&["ammo"])).is_err());
        assert!(template.field(&path(&["ammo", "normal_2"])).is_err());
        assert!(template.field(&path(&["ammo", "", "capacity"])).is_err());
        assert!(
            template
                .field(&path(&["ammo", "normal_2", "missing"]))
                .is_err()
        );
        assert!(template.field(&path(&["reload_speed", "extra"])).is_err());
    }

    #[test]
    fn validation_errors_and_atomicity() {
        let template = bowgun_template();

        let mut wrong_ver = rathalos_lbg_feature();
        wrong_ver.version = 2;
        assert!(template.validate(&mut wrong_ver).is_err());

        let mut missing_req = rathalos_lbg_feature();
        missing_req.data.as_object_mut().unwrap().remove("recoil");
        assert!(template.validate(&mut missing_req).is_err());

        let mut out_of_range = rathalos_lbg_feature();
        out_of_range.data["reload_speed"] = json!(6);
        assert!(template.validate(&mut out_of_range).is_err());

        let mut wrong_type = rathalos_lbg_feature();
        wrong_type.data["reload_speed"] = json!("2");
        assert!(template.validate(&mut wrong_type).is_err());

        let mut extra_root = rathalos_lbg_feature();
        extra_root.data["deviation"] = json!(1);
        assert!(template.validate(&mut extra_root).is_err());

        let mut extra_nested = rathalos_lbg_feature();
        extra_nested.data["ammo"]["normal_2"]["internal"] = json!(true);
        assert!(template.validate(&mut extra_nested).is_err());

        let mut atomic = rathalos_lbg_feature();
        atomic.data["ammo"]["normal_2"]["capacity"] = json!(0);
        let before = atomic.data.clone();
        assert!(template.validate(&mut atomic).is_err());
        assert_eq!(atomic.data, before);
    }

    #[test]
    fn array_enum_float_and_string_reference() {
        let template: FeatureTemplate = serde_json::from_value(json!({
            "id": "bow:charge",
            "version": 1,
            "fields": {
                "levels": {
                    "type": "array",
                    "required": true,
                    "min": 1,
                    "max": 4,
                    "items": {
                        "type": "object",
                        "fields": {
                            "shot_type": {
                                "type": "enum",
                                "required": true,
                                "values": ["rapid", "spread", "pierce"]
                            },
                            "level": { "type": "int", "required": true, "min": 1, "max": 5 },
                            "multiplier": {
                                "type": "float",
                                "min": 0.4,
                                "max": 2.0,
                                "default": 1.0,
                                "modifiable": true,
                                "operations": ["Multiply"]
                            }
                        }
                    }
                },
                "default_coating": { "type": "string", "ref": "coating_id" }
            }
        }))
        .unwrap();

        let mut feature = Feature {
            version: 1,
            data: json!({
                "levels": [
                    { "shot_type": "rapid", "level": 3 },
                    { "shot_type": "pierce", "level": 4, "multiplier": 1.5 }
                ],
                "default_coating": "power_2"
            }),
        };

        template
            .validate_with_refs(&mut feature, |kind, key| {
                kind == "coating_id" && key == "power_2"
            })
            .unwrap();
        assert_eq!(feature.data["levels"][0]["multiplier"], json!(1.0));

        let mult_field = template
            .field(&path(&["levels", "0", "multiplier"]))
            .unwrap();
        assert!(mult_field.allows("Multiply"));
        assert!(!mult_field.allows("Add"));
        assert!(
            template
                .field(&path(&["levels", "bad", "multiplier"]))
                .is_err()
        );
        assert!(template.field(&path(&["levels"])).is_err());

        let mut bad_enum = feature.clone();
        bad_enum.data["levels"][0]["shot_type"] = json!("cluster");
        assert!(template.validate(&mut bad_enum).is_err());

        let mut bad_float = feature.clone();
        bad_float.data["levels"][1]["multiplier"] = json!(2.5);
        assert!(template.validate(&mut bad_float).is_err());

        let mut empty_arr = feature.clone();
        empty_arr.data["levels"] = json!([]);
        assert!(template.validate(&mut empty_arr).is_err());

        let mut bad_coating = feature;
        bad_coating.data["default_coating"] = json!("unknown_coating");
        assert!(
            template
                .validate_with_refs(&mut bad_coating, |kind, key| {
                    kind == "coating_id" && key == "power_2"
                })
                .is_err()
        );
    }
}
