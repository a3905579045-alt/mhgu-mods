//! Convert legacy JSON at the file boundary. The live model only accepts the current shape.
use super::{Save, VERSION};
use crate::{Result, character::AFFIXES};
use alloc::{format, string::ToString};
use serde_json::{Map, Value};

pub(super) fn read(json: &[u8], character: u64) -> Result<Save> {
    #[derive(serde::Deserialize)]
    struct Header {
        version: u32,
    }
    let header: Header = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let save: Save = match header.version {
        VERSION => serde_json::from_slice(json),
        1 => serde_json::from_value(from_v1(json)?),
        v => return Err(format!("unsupported save version {v}")),
    }
    .map_err(|e| e.to_string())?;
    save.validate(character)?;
    Ok(save)
}

fn from_v1(json: &[u8]) -> Result<Value> {
    let mut file: Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let items = file["instances"]
        .as_array_mut()
        .ok_or("invalid inventory")?;
    for item in items {
        let item = item.as_object_mut().ok_or("invalid instance")?;
        let mut groups = match item.remove("tuning") {
            None => Map::new(),
            Some(Value::Object(groups)) => groups,
            _ => return Err("invalid legacy customization".into()),
        };
        if groups.contains_key(AFFIXES) {
            return Err("reserved legacy customization group".into());
        }
        if let Some(affixes) = item.remove("modifiers") {
            let values = affixes.as_array().ok_or("invalid legacy modifiers")?;
            if !values.is_empty() {
                groups.insert(AFFIXES.into(), affixes);
            }
        }
        if !groups.is_empty() {
            item.insert("modifiers".into(), Value::Object(groups));
        }
    }
    file["version"] = VERSION.into();
    Ok(file)
}
