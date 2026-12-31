//! Feature parameters, their schemas and the effects compiled by their owner.
use crate::{
    Result,
    stat::{FeatureStatKey, Modifier, Operation, OperationKind, Stat},
};
use alloc::{boxed::Box, collections::BTreeMap, format, string::String, vec::Vec};
use core::fmt::{Arguments, Display};
use serde::{Deserialize, Deserializer, Serialize, de::Error};
use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureTemplate {
    #[serde(default = "v1")]
    pub version: u32,
    /// A registered weapon plugin can scope its feature to its own SDK type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registered_kind: Option<u16>,
    pub fields: BTreeMap<String, Field>,
}

/// Only the resolved parameters belong in panels, caches and room snapshots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    #[serde(default = "v1")]
    pub version: u32,
    #[serde(flatten)]
    pub data: Value,
}

type Variants = BTreeMap<Vec<String>, BTreeMap<i32, Vec<Modifier>>>;

fn read_variants<'de, D: Deserializer<'de>>(input: D) -> core::result::Result<Variants, D::Error> {
    if input.is_human_readable() {
        return Err(D::Error::custom("feature variants are compiler output"));
    }
    Variants::deserialize(input)
}

/// The definition stays in the catalog. A content plugin can compile the
/// effects of a local parameter for this particular equipment node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeatureDefinition {
    #[serde(default = "v1")]
    pub version: u32,
    #[serde(flatten)]
    pub data: Value,
    #[serde(
        default,
        rename = "$variants",
        deserialize_with = "read_variants",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    variants: Variants,
}

impl FeatureDefinition {
    pub fn new(data: Value) -> Self {
        Self {
            version: 1,
            data,
            variants: BTreeMap::new(),
        }
    }

    pub(crate) fn params(&self) -> Feature {
        Feature {
            version: self.version,
            data: self.data.clone(),
        }
    }

    /// A build script supplies the results of its own calculation. The input
    /// path is relative to this feature and never names another feature.
    #[cfg(feature = "compiler")]
    pub fn bind(&mut self, path: &[&str], value: i32, modifiers: Vec<Modifier>) -> Result<()> {
        use alloc::collections::btree_map::Entry;

        let key = path.iter().map(|s| String::from(*s)).collect();
        let Entry::Vacant(case) = self.variants.entry(key).or_default().entry(value) else {
            return Err(format!("duplicate feature choice {path:?} = {value}"));
        };
        case.insert(modifiers);
        Ok(())
    }

    pub(crate) fn resolve<'a>(
        &'a self,
        params: &Feature,
        template: &FeatureTemplate,
        out: &mut Vec<&'a Modifier>,
    ) -> Result<()> {
        for (path, cases) in &self.variants {
            let field = template.field(path)?;
            let value = params
                .get(path)
                .and_then(|v| field.integer(v))
                .ok_or_else(|| format!("invalid feature parameter {path:?}"))?;
            if let Some(modifiers) = cases.get(&value) {
                out.extend(modifiers);
            }
        }
        Ok(())
    }

    /// Validate every compiled outcome, including ones without a local recipe.
    pub(crate) fn check_variants(
        &self,
        name: &str,
        template: &FeatureTemplate,
        features: &BTreeMap<String, Self>,
        mut check: impl FnMut(Modifier) -> Result<()>,
    ) -> Result<()> {
        for (path, cases) in &self.variants {
            let field = template.field(path)?;
            for (&value, modifiers) in cases {
                check_outputs(features, modifiers)?;
                // The compiler stores enum indices even for fields granting only SetString.
                let operation = if field.allows(OperationKind::SetString)
                    && let Value::String(key) = field.number(value, path)?
                {
                    Operation::SetString(key)
                } else {
                    Operation::Override(value)
                };
                check(Modifier {
                    stat: Stat::Feature(FeatureStatKey {
                        feature: name.into(),
                        path: path.clone(),
                    }),
                    operations: alloc::vec![operation],
                })?;
            }
        }
        Ok(())
    }
}

/// Once a choice has determined the item's stats and sockets, a later
/// modifier must not replace the choice while leaving those results intact.
pub(crate) fn check_outputs<'a>(
    features: &BTreeMap<String, FeatureDefinition>,
    modifiers: impl IntoIterator<Item = &'a Modifier>,
) -> Result<()> {
    for modifier in modifiers {
        if let Stat::Feature(key) = &modifier.stat
            && features
                .get(&key.feature)
                .is_some_and(|f| f.variants.contains_key(&key.path))
        {
            return Err(format!(
                "cannot overwrite resolved feature parameter {key:?}"
            ));
        }
    }
    Ok(())
}

// Both lookups walk literal keys. Only an array interprets a segment as an index.
macro_rules! at_path {
    ($root:expr, $path:expr, $get:ident) => {
        $path.iter().try_fold($root, |node, segment| match node {
            Value::Object(map) => map.$get(segment),
            Value::Array(items) => items.$get(segment.parse::<usize>().ok()?),
            _ => None,
        })
    };
}

impl FeatureDefinition {
    /// The definition value before instance modifiers and set effects.
    pub(crate) fn get(&self, path: &[String]) -> Option<&Value> {
        at_path!(&self.data, path, get)
    }
}

impl Feature {
    /// Resolve a parameter path against the values shown in the equipment panel.
    pub fn get(&self, path: &[String]) -> Option<&Value> {
        at_path!(&self.data, path, get)
    }

    /// The complete template was checked at binding. Only writable leaves can change.
    pub(crate) fn set(&mut self, path: &[String], value: Value) -> Result<()> {
        let node = at_path!(&mut self.data, path, get_mut).ok_or("missing field")?;
        *node = value;
        Ok(())
    }
}

fn v1() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Four-byte tag for a top-level integer, boolean or enum index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
    #[serde(flatten)]
    pub kind: FieldKind,
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operations: Vec<OperationKind>,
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
        /// Optional UI text. Definitions and network snapshots use the stable keys.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        labels: BTreeMap<String, String>,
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

impl Field {
    pub fn display_value<'a>(&'a self, key: &'a str) -> &'a str {
        match &self.kind {
            FieldKind::Enum { labels, .. } => labels.get(key).map_or(key, String::as_str),
            _ => key,
        }
    }

    // Enum names have to round-trip through their numeric option IDs, even
    // when the parameter is inside an object, an array or a map.
    fn unambiguous_choices(&self) -> bool {
        match &self.kind {
            FieldKind::Enum { values, labels } => {
                values
                    .iter()
                    .enumerate()
                    .all(|(i, v)| !values[..i].contains(v))
                    && labels
                        .iter()
                        .all(|(key, text)| values.contains(key) && !text.is_empty())
            }
            FieldKind::Object { fields } => fields.values().all(Self::unambiguous_choices),
            FieldKind::Array { items, .. } => items.unambiguous_choices(),
            FieldKind::Map { value, .. } => value.unambiguous_choices(),
            _ => true,
        }
    }

    // Keep the readable enum value in panels and snapshots. Numeric modifiers
    // and the weapon parameter ABI use the same zero-based choice index.
    pub(crate) fn integer(&self, value: &Value) -> Option<i32> {
        match &self.kind {
            FieldKind::Bool => value.as_bool().map(i32::from),
            FieldKind::Enum { values, .. } => {
                let name = value.as_str()?;
                values.iter().position(|v| v == name)?.try_into().ok()
            }
            _ => value.as_i64()?.try_into().ok(),
        }
    }

    pub(crate) fn number(&self, n: i32, path: &[String]) -> Result<Value> {
        if let FieldKind::Enum { values, .. } = &self.kind {
            return values
                .get(n as usize)
                .cloned()
                .map(Value::String)
                .ok_or_else(|| format!("{path:?}: invalid enum index {n}"));
        }
        self.checked_value(Value::from(n), path)
    }

    pub(crate) fn text(&self, s: &str, path: &[String]) -> Result<Value> {
        self.checked_value(Value::String(s.into()), path)
    }

    fn checked_value(&self, mut value: Value, path: &[String]) -> Result<Value> {
        validate_field(self, &mut value, format_args!("{path:?}"), &mut |_, _| true)?;
        Ok(value)
    }

    pub fn is_leaf(&self) -> bool {
        !matches!(
            self.kind,
            FieldKind::Object { .. } | FieldKind::Array { .. } | FieldKind::Map { .. }
        )
    }

    pub fn allows(&self, operation: OperationKind) -> bool {
        self.operations.contains(&operation)
            && match self.kind {
                FieldKind::Int { .. } | FieldKind::Float { .. } => {
                    operation != OperationKind::SetString
                }
                FieldKind::Enum { .. } => matches!(
                    operation,
                    OperationKind::Override | OperationKind::SetString
                ),
                FieldKind::String { .. } => operation == OperationKind::SetString,
                _ => false,
            }
    }
}

impl FeatureTemplate {
    pub(crate) fn check(&self, name: &str) -> Result<()> {
        if !name.contains(':')
            || self.version == 0
            || self.fields.contains_key("version")
            || self.fields.contains_key("$variants")
        {
            return Err(format!("invalid feature template {name}"));
        }
        for (key, field) in &self.fields {
            if let Some(tag) = &field.parameter
                && (self.registered_kind.is_none()
                    || tag.len() != 4
                    || !tag.bytes().all(|b| b.is_ascii_graphic())
                    || !matches!(
                        field.kind,
                        FieldKind::Int { .. } | FieldKind::Bool | FieldKind::Enum { .. }
                    ))
            {
                return Err(format!("{name}.{key}: invalid registered weapon parameter"));
            }
            if !field.unambiguous_choices() {
                return Err(format!(
                    "{name}.{key}: duplicate enum value or invalid label"
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn writable_field(
        &self,
        path: &[String],
        operations: &[Operation],
    ) -> Result<&Field> {
        let field = self.field(path)?;
        if !operations.iter().all(|op| field.allows(op.kind())) {
            return Err(format!("read-only operation {path:?}"));
        }
        Ok(field)
    }

    pub fn field(&self, path: &[String]) -> Result<&Field> {
        let (first, rest) = path.split_first().ok_or("field path must not be empty")?;
        if path.iter().any(String::is_empty) {
            return Err("field path contains an empty key".into());
        }
        let mut field = self
            .fields
            .get(first)
            .ok_or_else(|| format!("unknown field '{first}'"))?;
        for (i, key) in rest.iter().enumerate() {
            let prefix = || path[..=i].join(".");
            field = match &field.kind {
                FieldKind::Object { fields } => fields
                    .get(key)
                    .ok_or_else(|| format!("{}: unknown field '{key}'", prefix()))?,
                FieldKind::Map { value, .. } => value,
                FieldKind::Array { items, max, .. } => {
                    let index = key
                        .parse::<usize>()
                        .map_err(|_| format!("{}: invalid array index '{key}'", prefix()))?;
                    if max.is_some_and(|len| index >= len) {
                        return Err(format!("{}: array index '{key}' out of bounds", prefix()));
                    }
                    items
                }
                _ => {
                    return Err(format!(
                        "{}: cannot traverse into leaf field with '{key}'",
                        prefix()
                    ));
                }
            };
        }
        if !field.is_leaf() {
            return Err(format!(
                "{}: path does not point to a leaf field",
                path.join(".")
            ));
        }
        Ok(field)
    }

    pub fn validate(&self, feature: &mut Feature) -> Result<()> {
        self.validate_with_refs(feature, |_, _| true)
    }

    pub fn validate_with_refs(
        &self,
        feature: &mut Feature,
        mut check_ref: impl FnMut(&str, &str) -> bool,
    ) -> Result<()> {
        if feature.version != self.version {
            return Err(format!(
                "feature version mismatch (expected {}, got {})",
                self.version, feature.version
            ));
        }

        self.validate_data(&mut feature.data, &mut check_ref)
    }

    pub(crate) fn validate_data(
        &self,
        data: &mut Value,
        check_ref: RefValidator<'_>,
    ) -> Result<()> {
        // Commit defaults only after the complete value, including references, is valid.
        let mut root = data
            .as_object()
            .ok_or("feature data must be a JSON object")?
            .clone();
        validate_object(&self.fields, &mut root, format_args!(""), check_ref)?;
        *data = Value::Object(root);
        Ok(())
    }
}

fn check_reference(
    ref_kind: &str,
    key: &str,
    path: Arguments<'_>,
    check_ref: RefValidator<'_>,
) -> Result<()> {
    if key.is_empty() {
        return Err(format!(
            "{path}: reference key for '{ref_kind}' must not be empty"
        ));
    }
    if !check_ref(ref_kind, key) {
        return Err(format!("{path}: unknown {ref_kind} '{key}'"));
    }
    Ok(())
}

// Build paths lazily so valid features never allocate diagnostic strings.
fn validate_object(
    fields: &BTreeMap<String, Field>,
    map: &mut Map<String, Value>,
    prefix: Arguments<'_>,
    check_ref: RefValidator<'_>,
) -> Result<()> {
    for key in map.keys() {
        if !fields.contains_key(key) {
            return Err(format!("{prefix}{key}: unexpected field"));
        }
    }

    for (name, field) in fields {
        let value = match map.get_mut(name) {
            Some(value) => value,
            None => match &field.default {
                Some(default) => map.entry(name.clone()).or_insert_with(|| default.clone()),
                None if field.required => {
                    return Err(format!("{prefix}{name}: missing required field"));
                }
                None => continue,
            },
        };
        validate_field(field, value, format_args!("{prefix}{name}"), check_ref)?;
    }
    Ok(())
}

fn validate_range<T: PartialOrd + Display>(
    path: Arguments<'_>,
    label: &str,
    value: T,
    min: Option<T>,
    max: Option<T>,
) -> Result<()> {
    if let Some(min) = min
        && value < min
    {
        return Err(format!("{path}: {label} {value} is less than min {min}"));
    }
    if let Some(max) = max
        && value > max
    {
        return Err(format!("{path}: {label} {value} is greater than max {max}"));
    }
    Ok(())
}

fn validate_field(
    field: &Field,
    value: &mut Value,
    path: Arguments<'_>,
    check_ref: RefValidator<'_>,
) -> Result<()> {
    let expected = |ty: &str| format!("{path}: expected {ty}");
    match &field.kind {
        FieldKind::Int { min, max } => {
            let n = value.as_i64().ok_or_else(|| expected("integer"))?;
            validate_range(path, "value", n, *min, *max)
        }
        FieldKind::Float { min, max } => {
            let n = value.as_f64().ok_or_else(|| expected("number"))?;
            validate_range(path, "value", n, *min, *max)
        }
        FieldKind::Bool if value.is_boolean() => Ok(()),
        FieldKind::Bool => Err(expected("boolean")),
        FieldKind::String { reference } => {
            let s = value.as_str().ok_or_else(|| expected("string"))?;
            if let Some(kind) = reference {
                check_reference(kind, s, path, check_ref)?;
            }
            Ok(())
        }
        FieldKind::Enum { values, .. } => {
            let s = value.as_str().ok_or_else(|| expected("enum string"))?;
            if values.iter().any(|allowed| allowed == s) {
                Ok(())
            } else {
                Err(format!("{path}: invalid enum value '{s}'"))
            }
        }
        FieldKind::Object { fields } => {
            let map = value.as_object_mut().ok_or_else(|| expected("object"))?;
            validate_object(fields, map, format_args!("{path}."), check_ref)
        }
        FieldKind::Array { items, min, max } => {
            let array = value.as_array_mut().ok_or_else(|| expected("array"))?;
            validate_range(path, "array length", array.len(), *min, *max)?;
            for (i, item) in array.iter_mut().enumerate() {
                validate_field(items, item, format_args!("{path}[{i}]"), check_ref)?;
            }
            Ok(())
        }
        FieldKind::Map {
            key,
            value: entry,
            min,
            max,
        } => {
            let map = value
                .as_object_mut()
                .ok_or_else(|| expected("map object"))?;
            validate_range(path, "map length", map.len(), *min, *max)?;
            for (name, item) in map.iter_mut() {
                let child = format_args!("{path}.{name}");
                if let Some(kind) = key {
                    check_reference(kind, name, child, check_ref)?;
                }
                validate_field(entry, item, child, check_ref)?;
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

    #[test]
    fn enum_labels_never_replace_identifiers_or_change_indices() {
        let template: FeatureTemplate = serde_json::from_value(json!({
            "fields":{"finish":{"type":"enum","values":["standard","heavy"],
                "labels":{"heavy":"厚重"},"default":"standard"}}
        }))
        .unwrap();
        template.check("demo:weapon").unwrap();
        let field = &template.fields["finish"];
        assert_eq!(field.display_value("heavy"), "厚重");
        assert_eq!(field.display_value("standard"), "standard");
        assert_eq!(field.integer(&json!("heavy")), Some(1));
        assert_eq!(field.integer(&json!("厚重")), None);
        let mut invalid = template;
        let FieldKind::Enum { labels, .. } = &mut invalid.fields.get_mut("finish").unwrap().kind
        else {
            unreachable!()
        };
        labels.insert("unknown".into(), "无".into());
        assert!(invalid.check("demo:weapon").is_err());
    }

    fn bowgun_template() -> FeatureTemplate {
        serde_json::from_value(json!({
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
                                "operations": ["Add", "Override"]
                            },
                            "enabled": { "type": "bool", "default": true }
                        }
                    }
                }
            }
        }))
        .unwrap()
    }

    fn sample_ammo() -> Feature {
        serde_json::from_value(json!({
            "reload_speed": 2,
            "recoil": 1,
            "ammo": {
                "normal_2": { "capacity": 6, "enabled": false },
                "pierce_2": { "capacity": 4 }
            }
        }))
        .unwrap()
    }

    #[test]
    fn bowgun_ammo_defaults_roundtrip_and_refs() {
        let template = bowgun_template();
        let mut feature = sample_ammo();

        let template_rt: FeatureTemplate =
            serde_json::from_str(&serde_json::to_string(&template).unwrap()).unwrap();
        assert_eq!(template, template_rt);

        let feature_rt: Feature =
            serde_json::from_str(&serde_json::to_string(&feature).unwrap()).unwrap();
        assert_eq!(feature, feature_rt);

        template.validate(&mut feature).unwrap();
        assert_eq!(feature.version, 1);
        assert_eq!(feature.data["ammo"]["pierce_2"]["enabled"], json!(true));
        assert_eq!(feature.data["ammo"]["normal_2"]["enabled"], json!(false));

        let registered = ["normal_2", "pierce_2"];
        template
            .validate_with_refs(&mut feature, |kind, key| {
                kind == "ammo_id" && registered.contains(&key)
            })
            .unwrap();

        let mut bad_ref = sample_ammo();
        bad_ref.data["ammo"]["unknown"] = json!({ "capacity": 2 });
        let original = bad_ref.clone();
        let err = template
            .validate_with_refs(&mut bad_ref, |kind, key| {
                kind == "ammo_id" && registered.contains(&key)
            })
            .unwrap_err();
        assert!(err.contains("ammo.unknown: unknown ammo_id"));
        assert_eq!(bad_ref, original);
    }

    #[test]
    fn field_lookup_and_permissions() {
        let template = bowgun_template();

        let capacity = template
            .field(&path(&["ammo", "normal_2", "capacity"]))
            .unwrap();
        assert!(capacity.allows(OperationKind::Add));
        assert!(capacity.allows(OperationKind::Override));
        assert!(!capacity.allows(OperationKind::Multiply));

        let enabled = template
            .field(&path(&["ammo", "normal_2", "enabled"]))
            .unwrap();
        assert!(!enabled.allows(OperationKind::Override));

        let reload_speed = template.field(&path(&["reload_speed"])).unwrap();
        assert!(!reload_speed.allows(OperationKind::Add));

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
    fn permissions_keep_the_v1_names_and_reject_typos() {
        use crate::stat::{Operation, Ratio};
        let operations = [
            Operation::Add(1),
            Operation::Multiply(Ratio::new(3, 2).unwrap()),
            Operation::AddAfterMul(2),
            Operation::Override(4),
            Operation::Remove,
        ];
        let names = ["Add", "Multiply", "AddAfterMul", "Override", "Remove"];
        let field: Field =
            serde_json::from_value(json!({"type":"int", "operations":names})).unwrap();
        assert_eq!(field.operations, operations.each_ref().map(Operation::kind));
        assert_eq!(
            serde_json::to_value(&field).unwrap()["operations"],
            json!(names)
        );
        assert_eq!(
            serde_cbor::to_vec(&field.operations).unwrap(),
            serde_cbor::to_vec(&names).unwrap()
        );
        assert!(
            serde_json::from_value::<Field>(json!({"type":"int", "operations":["Overide"]}))
                .is_err()
        );
    }

    #[test]
    fn modifiers_follow_literal_map_keys_and_check_the_final_array_value() {
        use crate::{
            content::Catalog,
            stat::{FeatureStatKey, Modifier, Operation, Stat, Stats},
        };
        let mut catalog = Catalog::default();
        let template: FeatureTemplate = serde_json::from_value(json!({"fields":{
            "a/b~c.d": {"type":"map", "value":{"type":"array", "items":{
                "type":"int", "min":1, "max":9, "operations":["Add"]
            }}}
        }}))
        .unwrap();
        let mut feature: Feature =
            serde_json::from_value(json!({"a/b~c.d":{"01":[1, 8], "1":[1, 2]}})).unwrap();
        template.validate(&mut feature).unwrap();
        catalog.templates.insert("test:table".into(), template);
        let mut features = BTreeMap::from([(String::from("test:table"), feature)]);
        let mut stats = Stats::new();
        let change = |index: &str, amount| Modifier {
            stat: Stat::Feature(FeatureStatKey {
                feature: "test:table".into(),
                path: path(&["a/b~c.d", "01", index]),
            }),
            operations: alloc::vec![Operation::Add(amount)],
        };
        let mut apply = |changes: &[Modifier], optional| {
            catalog.apply(&mut stats, &mut features, changes, optional)
        };
        assert!(!apply(&[change("2", 1)], true).unwrap());
        assert!(apply(&[change("2", 1)], false).is_err());
        assert!(apply(&[change("1", 3), change("1", -2)], false).unwrap());
        assert!(apply(&[change("1", 1)], false).is_err());
        assert!(stats.is_empty());
        assert_eq!(
            features["test:table"].data,
            json!({"a/b~c.d":{"01":[1, 9], "1":[1, 2]}})
        );
    }

    #[test]
    fn string_assignments_require_permission_and_a_single_writer() {
        use crate::{content::Catalog, stat::Stats};
        let mut catalog = Catalog::default();
        let template: FeatureTemplate = serde_json::from_value(json!({"fields": {
            "name": {"type":"string", "default":"", "operations":["SetString"]},
            "locked": {"type":"string", "default":""},
            "count": {"type":"int", "default":0, "operations":["Override"]},
            "mode": {"type":"enum", "default":"heavy", "values":["heavy","keen"], "operations":["SetString"]},
        }})).unwrap();
        let mut feature = Feature {
            version: 1,
            data: json!({}),
        };
        template.validate(&mut feature).unwrap();
        catalog.templates.insert("test:weapon".into(), template);
        let mut features = BTreeMap::from([(String::from("test:weapon"), feature)]);
        let change = |key: &str, value: &str| Modifier {
            stat: Stat::Feature(FeatureStatKey {
                feature: "test:weapon".into(),
                path: path(&[key]),
            }),
            operations: alloc::vec![Operation::SetString(value.into())],
        };
        let name = change("name", "月隐");
        let mut stats = Stats::new();
        let mut apply =
            |changes: &[Modifier]| catalog.apply(&mut stats, &mut features, changes, false);
        assert!(apply(&[change("locked", "x")]).is_err());
        assert!(apply(&[change("count", "1")]).is_err());
        assert!(apply(&[change("mode", "invalid")]).is_err());
        assert!(apply(&[name.clone(), name.clone()]).is_err());
        let mut mixed = name.clone();
        mixed.operations.push(Operation::Override(1));
        assert!(apply(&[mixed]).is_err());
        let mut physical = name.clone();
        physical.stat = Stat::Attack;
        assert!(apply(&[physical]).is_err());
        assert!(apply(&[name, change("mode", "keen")]).unwrap());
        assert_eq!(features["test:weapon"].data["name"], "月隐");
        assert_eq!(features["test:weapon"].data["mode"], "keen");
        assert!(stats.is_empty());
    }

    #[test]
    fn validation_errors_and_atomicity() {
        let template = bowgun_template();

        let mut wrong_ver = sample_ammo();
        wrong_ver.version = 2;
        assert!(template.validate(&mut wrong_ver).is_err());

        let mut missing_req = sample_ammo();
        missing_req.data.as_object_mut().unwrap().remove("recoil");
        assert!(template.validate(&mut missing_req).is_err());

        let mut out_of_range = sample_ammo();
        out_of_range.data["reload_speed"] = json!(6);
        assert!(template.validate(&mut out_of_range).is_err());

        let mut wrong_type = sample_ammo();
        wrong_type.data["reload_speed"] = json!("2");
        assert!(template.validate(&mut wrong_type).is_err());

        let mut extra_root = sample_ammo();
        extra_root.data["deviation"] = json!(1);
        assert!(template.validate(&mut extra_root).is_err());

        let mut extra_nested = sample_ammo();
        extra_nested.data["ammo"]["normal_2"]["internal"] = json!(true);
        assert!(template.validate(&mut extra_nested).is_err());

        let mut atomic = sample_ammo();
        // "ammo" receives defaults before the later "recoil" field fails validation.
        atomic.data["recoil"] = json!(6);
        let before = atomic.data.clone();
        assert!(template.validate(&mut atomic).is_err());
        assert_eq!(atomic.data, before);
    }

    #[test]
    fn array_enum_float_and_string_reference() {
        let template: FeatureTemplate = serde_json::from_value(json!({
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
        assert_eq!(feature.data["levels"][1]["multiplier"], json!(1.5));

        let mult_field = template
            .field(&path(&["levels", "0", "multiplier"]))
            .unwrap();
        assert!(mult_field.allows(OperationKind::Multiply));
        assert!(!mult_field.allows(OperationKind::Add));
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
        let err = template.validate(&mut bad_float).unwrap_err();
        assert!(err.starts_with("levels[1].multiplier:"));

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
