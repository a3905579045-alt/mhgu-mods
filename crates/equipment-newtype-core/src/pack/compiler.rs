//! Host-only YAML input. A sibling directory contributes tables to one pack.
extern crate std;

use self::std::{fs, io, path::Path};
use super::Pack;
use crate::Result;
use alloc::{format, string::ToString, vec::Vec};
use serde_yaml_ng::{self as yaml, Mapping, Value};

impl Pack {
    /// Compile a complete in-memory document.
    pub fn compile(source: &[u8]) -> Result<Self> {
        Self::from_yaml(yaml::from_slice(source).map_err(|e| e.to_string())?)
    }

    pub fn compile_file(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        Self::from_yaml(read_source(path)?).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn from_yaml(doc: Value) -> Result<Self> {
        // Keep data-bearing enums as ordinary mappings, e.g. after_draw: {seconds: 5}.
        let mut pack: Self =
            yaml::with::singleton_map_recursive::deserialize(doc).map_err(|e| e.to_string())?;
        pack.check()?;
        Ok(pack)
    }
}

fn read(path: &Path) -> Result<Value> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    yaml::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Read the editable document before binding templates or filling defaults.
pub fn read_source(path: impl AsRef<Path>) -> Result<Value> {
    let path = path.as_ref();
    let mut root = read(path)?;
    let dir = path.with_extension("");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(root),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut files = Vec::new();
    for entry in entries {
        let file = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if file.extension().is_some_and(|ext| ext == "yaml") && file.is_file() {
            files.push(file);
        }
    }
    files.sort();
    let definitions = root
        .get_mut("definitions")
        .and_then(Value::as_mapping_mut)
        .ok_or_else(|| format!("{}: expected definitions mapping", path.display()))?;
    for file in files {
        merge(definitions, read(&file)?).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(root)
}

// Only merge table entries. Never deep-merge two definitions of the same ID.
fn merge(definitions: &mut Mapping, part: Value) -> Result<()> {
    let Value::Mapping(tables) = part else {
        return Err("expected definition tables".into());
    };
    for (key, entries) in tables {
        let name = key.as_str().ok_or("expected table name")?;
        let Value::Mapping(entries) = entries else {
            return Err(format!("expected {name} mapping"));
        };
        let table = definitions
            .entry(key.clone())
            .or_insert_with(|| Mapping::new().into())
            .as_mapping_mut()
            .ok_or_else(|| format!("expected {name} mapping"))?;
        for (id, value) in entries {
            let key = id
                .as_str()
                .ok_or_else(|| format!("expected string ID in {name}"))?;
            if table.contains_key(key) {
                return Err(format!("duplicate {name}.{key}"));
            }
            table.insert(id, value);
        }
    }
    Ok(())
}
