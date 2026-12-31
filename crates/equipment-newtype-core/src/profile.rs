//! Read-only equipment details. Only the current outfit crosses the network.
//! The SDK owns the tagged envelope, GU fields, sender identity and lifetime.
use crate::{
    character::{Slot, Sockets},
    content::{Catalog, Model, Table, base_stats},
    feature::Feature,
    frame,
    session::Session,
    stat::Stats,
    weapon::{Weapon, offhand::Attribute},
};
use alloc::{collections::BTreeMap, string::String, vec::Vec};
use serde::{Deserialize, Serialize};

pub const TAG: [u8; 4] = *b"NTL\x01";
// Fastest writes a 128 KiB window even for a single small block.
const WINDOW: u64 = 128 * 1024;
const MAX_CBOR: usize = 8 * 1024;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct EquipmentSnapshot {
    pub equipment: BTreeMap<Slot, EquippedItem>,
    #[serde(with = "base_stats")]
    pub stats: Stats,
    /// Usable length after equipment effects, frozen by the sender.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sharpness_limit: Option<u16>,
    /// Only sent when the weapon panel differs from the outfit's offhand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_offhand: Option<i16>,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub skills: Table<u16>,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub series: Table<u16>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct EquippedItem {
    pub equipment: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armor_level: Option<u16>,
    #[serde(with = "base_stats")]
    pub stats: Stats,
    #[serde(default, skip_serializing_if = "Table::is_empty")]
    pub features: Table<Feature>,
    #[serde(default, skip_serializing_if = "Sockets::is_empty")]
    pub sockets: Sockets,
}

impl EquippedItem {
    pub fn name<'a>(&'a self, catalog: &'a Catalog) -> &'a str {
        self.name
            .as_deref()
            .unwrap_or_else(|| catalog.equipment_name(&self.equipment))
    }
}

impl EquipmentSnapshot {
    pub fn capture(session: &mut Session) -> Option<Self> {
        let mut equipment = BTreeMap::new();
        let mut base_offhand = None;
        for (slot, id) in session.snapshot()?.outfit.equipped.clone() {
            let panel = session.panel(id).ok()?;
            let active = session.snapshot()?;
            let item = session.saved()?.instances.get(&id)?;
            // Set bonuses and skills may have changed the weapon after panel settlement.
            let features = if slot == Slot::Weapon {
                if let Some(off) = panel.weapon.as_ref().and_then(|w| w.offhand.as_ref())
                    && Some(off) != active.weapon.offhand.as_ref()
                {
                    base_offhand = Some(off.amount);
                }
                &active.weapon_features
            } else {
                &panel.features
            };
            equipment.insert(
                slot,
                EquippedItem {
                    equipment: item.equipment.clone(),
                    name: active.names.get(&slot).cloned(),
                    appearance: active.appearances.get(&slot).cloned(),
                    armor_level: item.armor_level,
                    stats: panel.stats.clone(),
                    features: features.clone(),
                    sockets: item.sockets.clone(),
                },
            );
        }
        let active = session.snapshot()?;
        Some(Self {
            equipment,
            stats: active.stats.clone(),
            base_offhand,
            sharpness_limit: active
                .weapon
                .sharpness
                .map(|edge| edge.limit(active.sharpness_bonus())),
            skills: active
                .skills
                .iter()
                .map(|(id, level)| (id.clone(), level.active))
                .collect(),
            series: active.counts.clone(),
        })
    }

    pub fn encode(&self) -> Option<Vec<u8>> {
        let body = serde_cbor::to_vec(self).ok()?;
        (body.len() <= MAX_CBOR).then(|| frame::compress(&body))
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let body = frame::decompress(bytes, WINDOW, MAX_CBOR).ok()?;
        let result: Self = serde_cbor::from_slice(&body).ok()?;
        if !result.equipment.contains_key(&Slot::Weapon)
            || result.equipment.iter().any(|(slot, item)| {
                item.equipment.is_empty()
                    || item
                        .name
                        .as_deref()
                        .is_some_and(|s| !crate::character::valid_name(s))
                    || slot.is_armor() != item.armor_level.is_some()
                    || item.armor_level == Some(0)
            })
        {
            return None;
        }
        Some(result)
    }

    /// Pair the single-piece main hand in EquippedItem.stats with the
    /// corresponding offhand. The overview keeps both outfit values.
    pub fn piece_offhand(&self, weapon: &Weapon) -> Option<Attribute> {
        let mut off = weapon.offhand.clone()?;
        if let Some(amount) = self.base_offhand {
            off.amount = amount;
        }
        Some(off)
    }

    /// Normalize the received copy once. Page selection and weapon parameters
    /// must use the same validated features and the sender's original stats.
    pub fn resolve_weapon(&mut self, catalog: &Catalog) -> Option<(Model, Weapon)> {
        let item = self.equipment.get_mut(&Slot::Weapon)?;
        let definition = catalog.equipment.get(&item.equipment)?;
        if definition.slot != Slot::Weapon {
            return None;
        }
        let model = definition.model?;
        item.features.retain(|key, feature| {
            catalog
                .templates
                .get(key)
                .is_some_and(|t| t.validate(feature).is_ok())
        });
        let weapon = Weapon::resolve(model, &item.features, &catalog.templates).ok()?;
        Some((model, weapon))
    }
}
