//! NTC v1: fixed little-endian directory followed by typed CBOR metadata and definitions.
//! Maps are ordered and enum variants have explicit names. No Rust memory layout is persisted.
use crate::{
    Result,
    content::{Catalog, Table},
};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::{fmt, hash::Hasher};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, Error, MapAccess, SeqAccess, Visitor},
};
use serde_json::Value;
use twox_hash::XxHash64;

// serde_json::Value normally keeps the last occurrence of a key. A misspelled duplicate
// capacity or ingredient must fail the build instead of silently changing a recipe.
struct Unique(Value);
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = Unique;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON without duplicate keys")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> core::result::Result<Unique, A::Error> {
                let mut out = serde_json::Map::new();
                while let Some((name, Unique(value))) = map.next_entry::<String, Unique>()? {
                    if out.contains_key(&name) {
                        return Err(A::Error::custom(format!("duplicate key {name}")));
                    }
                    out.insert(name, value);
                }
                Ok(Unique(Value::Object(out)))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> core::result::Result<Unique, A::Error> {
                let mut out = Vec::new();
                while let Some(Unique(value)) = seq.next_element()? {
                    out.push(value);
                }
                Ok(Unique(Value::Array(out)))
            }
            fn visit_i64<E: Error>(self, v: i64) -> core::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_u64<E: Error>(self, v: u64) -> core::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_f64<E: Error>(self, v: f64) -> core::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_bool<E: Error>(self, v: bool) -> core::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_str<E: Error>(self, v: &str) -> core::result::Result<Unique, E> {
                Ok(Unique(v.into()))
            }
            fn visit_unit<E: Error>(self) -> core::result::Result<Unique, E> {
                Ok(Unique(Value::Null))
            }
        }
        d.deserialize_any(Object)
    }
}
pub(crate) fn parse_json<T: DeserializeOwned>(source: &[u8]) -> Result<T> {
    let value: Unique = serde_json::from_slice(source).map_err(|e| e.to_string())?;
    serde_json::from_value(value.0).map_err(|e| e.to_string())
}

fn hash(data: &[u8]) -> u64 {
    let mut h = XxHash64::with_seed(0);
    h.write(data);
    h.finish()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub namespace: String,
    pub version: u32,
    #[serde(default)]
    pub requires: Table<u32>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub manifest: Manifest,
    pub definitions: Catalog,
}
const HEADER: usize = 24;
const MAGIC: &[u8; 4] = b"NTC\x01";
pub const LIMIT: usize = 4 * 1024 * 1024;

impl Pack {
    pub fn compile(json: &[u8]) -> Result<Self> {
        let mut pack: Self = parse_json(json)?;
        pack.check()?;
        Ok(pack)
    }
    fn check(&mut self) -> Result<()> {
        if self.manifest.version == 0 || self.manifest.namespace.is_empty() {
            return Err("invalid pack identity".into());
        }
        crate::weapon::bind_templates(&mut self.definitions)?;
        for (name, def) in &self.definitions.equipment {
            for (id, feature) in &def.features {
                let version = self
                    .definitions
                    .templates
                    .get(id)
                    .map(|t| t.version)
                    .or_else(|| self.manifest.requires.get(id).copied());
                if version != Some(feature.version) {
                    return Err(format!(
                        "{name}: unbound template {id} v{}",
                        feature.version
                    ));
                }
            }
        }
        self.definitions.validate()
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        let meta = serde_cbor::to_vec(&self.manifest).map_err(|e| e.to_string())?;
        // Keep the serialized contract limited to the authored fields and feature
        // versions. The game supplies its native schemas just as the compiler did.
        let mut portable = self.definitions.clone();
        portable
            .templates
            .retain(|name, _| !crate::weapon::builtin(name));
        let data = serde_cbor::to_vec(&portable).map_err(|e| e.to_string())?;
        let offset = (HEADER + meta.len()).next_multiple_of(4);
        if offset + data.len() > LIMIT {
            return Err("pack too large".into());
        }
        let mut out = Vec::with_capacity(offset + data.len());
        out.extend_from_slice(MAGIC);
        for n in [meta.len(), offset, data.len()] {
            out.extend_from_slice(&(n as u32).to_le_bytes());
        }
        out.resize(HEADER, 0);
        out.extend_from_slice(&meta);
        out.resize(offset, 0);
        out.extend_from_slice(&data);
        let checksum = hash(&out[HEADER..]);
        out[16..24].copy_from_slice(&checksum.to_le_bytes());
        Ok(out)
    }
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if !(HEADER..=LIMIT).contains(&bytes.len()) || &bytes[..4] != MAGIC {
            return Err("unknown NTC version or size".into());
        }
        let word = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        let (meta, offset, size) = (word(4), word(8), word(12));
        if meta > bytes.len() - HEADER
            || offset != (HEADER + meta).next_multiple_of(4)
            || offset.checked_add(size) != Some(bytes.len())
            || hash(&bytes[HEADER..]).to_le_bytes() != bytes[16..24]
        {
            return Err("invalid NTC directory or checksum".into());
        }
        let mut pack = Self {
            manifest: serde_cbor::from_slice(&bytes[HEADER..HEADER + meta])
                .map_err(|e| e.to_string())?,
            definitions: serde_cbor::from_slice(&bytes[offset..]).map_err(|e| e.to_string())?,
        };
        pack.check()?;
        Ok(pack)
    }
}

#[derive(Default)]
pub struct Registry {
    packs: Table<Pack>,
}

impl Registry {
    pub fn register(&mut self, pack: Pack) -> Result<bool> {
        let id = pack.manifest.namespace.clone();
        if let Some(old) = self.packs.get(&id) {
            return if *old == pack {
                Ok(false)
            } else {
                Err(format!("conflicting pack {id}"))
            };
        }
        // Reject the incoming pack here. A later collision must not prevent
        // unrelated, already registered equipment from loading on every slot.
        for previous in self.packs.values() {
            macro_rules! check {
                ($($field:ident),+) => {$(
                    for (key, value) in &pack.definitions.$field {
                        if previous.definitions.$field.get(key).is_some_and(|old| old != value) {
                            return Err(format!("{id}: conflicting {} {key:?}", stringify!($field)));
                        }
                    }
                )+}
            }
            check!(
                groups,
                equipment,
                skills,
                series,
                decorations,
                starter,
                recipes,
                templates,
                migrations
            );
        }
        self.packs.insert(id, pack);
        Ok(true)
    }

    /// Publish only after all present declarations have been checked. A missing template
    /// leaves its instances intact and is diagnosed when their panels are requested.
    pub fn bind(&self) -> Result<Catalog> {
        let mut catalog = Catalog::default();
        for pack in self.packs.values() {
            let input = &pack.definitions;
            macro_rules! merge {
                ($($table:ident),+) => {$(
                    catalog.$table.extend(input.$table.clone());
                )+}
            }
            merge!(
                groups,
                equipment,
                skills,
                series,
                decorations,
                starter,
                recipes,
                templates,
                migrations
            );
        }
        catalog.validate()?;
        Ok(catalog)
    }
}
