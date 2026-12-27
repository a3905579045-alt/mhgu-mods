//! Persistent state. All equipment and socket references survive box sorting.
use crate::{Result, content::Catalog, stat::Modifier};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::String,
    vec::Vec,
};
use serde::{Deserialize, Serialize};

pub type Id = u64;
pub type Sockets = BTreeMap<u16, String>;
pub type Counts = BTreeMap<String, u32>;
pub type Equipped = BTreeMap<Slot, Id>;
/// Only explicit armor overrides. A missing part follows the currently equipped item.
pub type ArmorAppearances = BTreeMap<Slot, String>;
pub const CAPACITY: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum System {
    #[default]
    Classic,
    Newtype,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Weapon,
    Head,
    Chest,
    Arms,
    Waist,
    Legs,
    Charm,
}

impl Slot {
    pub fn is_armor(self) -> bool {
        matches!(
            self,
            Self::Head | Self::Chest | Self::Arms | Self::Waist | Self::Legs
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub id: Id,
    pub equipment: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon_appearance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armor_level: Option<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<Modifier>,
    /// Each customization group holds its effective modifiers, separate from earned affixes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tuning: BTreeMap<String, Vec<Modifier>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sockets: Sockets,
}
impl Instance {
    pub(crate) fn all_modifiers(&self) -> impl Iterator<Item = &Modifier> + Clone {
        self.modifiers.iter().chain(self.tuning.values().flatten())
    }

    pub fn new(id: Id, equipment: &str, slot: Slot) -> Self {
        Self {
            id,
            equipment: equipment.into(),
            weapon_appearance: None,
            armor_level: slot.is_armor().then_some(1),
            modifiers: Vec::new(),
            tuning: BTreeMap::new(),
            sockets: Sockets::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Outfit {
    pub equipped: Equipped,
    pub style: u16,
    pub arts: Vec<u16>,
    pub sp: u8,
}

impl Outfit {
    pub(crate) fn valid_arts(&self) -> bool {
        self.arts.len() <= 3
            && self.sp >> self.arts.len() == 0
            && self.arts.iter().enumerate().all(|(i, &art)| {
                if art == 0 {
                    self.sp & (1 << i) == 0
                } else {
                    !self.arts[..i].contains(&art)
                }
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    pub outfit: Outfit,
    pub sockets: BTreeMap<Id, Sockets>,
}

/// A named set of armor overrides. Omitted parts keep following the worn item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmorPreset {
    pub name: String,
    pub parts: ArmorAppearances,
}

impl ArmorPreset {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty()
            || self.name.encode_utf16().count() > 12
            || self.name.chars().any(char::is_control)
        {
            return Err("组合名称无效".into());
        }
        if self.parts.is_empty()
            || self
                .parts
                .iter()
                .any(|(slot, key)| !slot.is_armor() || key.is_empty())
        {
            return Err("幻化组合部位无效".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Save {
    pub version: u32,
    pub character_id: u64,
    pub generation: u64,
    pub preferred_system: System,
    pub next_id: Id,
    #[serde(with = "by_id")]
    pub instances: BTreeMap<Id, Instance>,
    #[serde(flatten)]
    pub outfit: Outfit,
    #[serde(default)]
    pub armor_appearances: ArmorAppearances,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub armor_presets: Vec<ArmorPreset>,
    /// Free stock only. Socketed jewels belong to their instance, even in storage.
    pub decorations: Counts,
    pub loadouts: Vec<Preset>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plugin_data: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub migrations: BTreeMap<String, u32>,
}

mod by_id {
    use super::*;
    use serde::{
        Deserializer, Serializer,
        de::{Error, SeqAccess, Visitor},
    };
    pub fn serialize<S: Serializer>(
        items: &BTreeMap<Id, Instance>,
        s: S,
    ) -> core::result::Result<S::Ok, S::Error> {
        s.collect_seq(items.values())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> core::result::Result<BTreeMap<Id, Instance>, D::Error> {
        struct Inventory;
        impl<'de> Visitor<'de> for Inventory {
            type Value = BTreeMap<Id, Instance>;
            fn expecting(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.write_str("an array of equipment instances")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> core::result::Result<Self::Value, A::Error> {
                let mut items = BTreeMap::new();
                while let Some(item) = seq.next_element::<Instance>()? {
                    if items.len() >= CAPACITY {
                        return Err(A::Error::custom("装备箱已满"));
                    }
                    if items.insert(item.id, item).is_some() {
                        return Err(A::Error::custom("duplicate instance id"));
                    }
                }
                Ok(items)
            }
        }
        d.deserialize_seq(Inventory)
    }
}

impl Save {
    pub fn has_equipment_space(&self) -> bool {
        self.instances.len() < CAPACITY && self.next_id != Id::MAX
    }

    pub(crate) fn initial(character_id: u64, catalog: &Catalog) -> Result<Self> {
        let starter = catalog.starter.as_ref().ok_or("missing starter")?;
        let mut save = Self {
            version: 1,
            character_id,
            generation: 0,
            preferred_system: System::Newtype,
            next_id: 1,
            instances: BTreeMap::new(),
            outfit: Outfit::default(),
            armor_appearances: ArmorAppearances::new(),
            armor_presets: Vec::new(),
            decorations: Counts::new(),
            loadouts: Vec::new(),
            plugin_data: BTreeMap::new(),
            migrations: catalog.current_versions(),
        };
        for (definition, equipped) in starter.items() {
            let slot = catalog
                .equipment
                .get(definition)
                .ok_or_else(|| format!("unknown starter equipment {definition}"))?
                .slot;
            let item = Instance::new(save.next_id, definition, slot);
            if equipped {
                save.outfit.equipped.insert(slot, item.id);
            }
            save.instances.insert(item.id, item);
            save.next_id += 1;
        }
        save.validate(character_id)?;
        Ok(save)
    }

    /// Structural checks only. A missing content pack must not erase an instance or preset.
    pub fn validate(&self, character: u64) -> Result<()> {
        if self.version != 1 {
            return Err(format!("unsupported save version {}", self.version));
        }
        if self.character_id == 0 || self.character_id != character {
            return Err("different character".into());
        }
        if self.instances.len() > CAPACITY || self.next_id == 0 {
            return Err("invalid inventory".into());
        }
        if self
            .armor_appearances
            .iter()
            .any(|(slot, id)| !slot.is_armor() || id.is_empty())
        {
            return Err("invalid armor appearance".into());
        }
        for (&id, item) in &self.instances {
            if id == 0
                || id >= self.next_id
                || item.id != id
                || item.equipment.is_empty()
                || item
                    .weapon_appearance
                    .as_ref()
                    .is_some_and(String::is_empty)
                || item.armor_level == Some(0)
                || item
                    .sockets
                    .iter()
                    .any(|(&key, j)| key == 0 || j.is_empty())
            {
                return Err(format!("invalid instance {id}"));
            }
            if item
                .tuning
                .iter()
                .any(|(key, mods)| key.trim().is_empty() || mods.is_empty())
            {
                return Err("invalid tuning group".into());
            }
            for m in item.all_modifiers() {
                m.validate()?;
            }
        }
        let check = |outfit: &Outfit| {
            let mut seen = BTreeSet::new();
            outfit.equipped.contains_key(&Slot::Weapon)
                && outfit.valid_arts()
                && outfit
                    .equipped
                    .values()
                    .all(|id| self.instances.contains_key(id) && seen.insert(id))
        };
        if !check(&self.outfit)
            || self
                .decorations
                .iter()
                .any(|(id, n)| id.is_empty() || *n == 0)
        {
            return Err("invalid equipped instance or decoration inventory".into());
        }
        for preset in &self.armor_presets {
            preset.validate()?;
        }
        for preset in &self.loadouts {
            if !check(&preset.outfit)
                || preset.sockets.iter().any(|(id, row)| {
                    !preset.outfit.equipped.values().any(|v| v == id)
                        || row.iter().any(|(&key, j)| key == 0 || j.is_empty())
                })
            {
                return Err(format!("invalid preset {}", preset.name));
            }
        }
        Ok(())
    }
}

pub(crate) fn grant(stock: &mut Counts, jewel: &str) -> Result<()> {
    let n = stock.entry(jewel.into()).or_default();
    *n = n.checked_add(1).ok_or("decoration count overflow")?;
    Ok(())
}
pub(crate) fn take(stock: &mut Counts, jewel: &str) -> Result<()> {
    let n = stock.get_mut(jewel).ok_or("珠子数量不足")?;
    *n = n.checked_sub(1).ok_or("empty stock")?;
    if *n == 0 {
        stock.remove(jewel);
    }
    Ok(())
}
