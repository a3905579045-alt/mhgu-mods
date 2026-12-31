//! Equipment and jewels share one structured representation in JSON and NTC.
use crate::stat::{Ailment, Element, Stat, Stats};
use alloc::{collections::BTreeMap, string::String};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct BaseStats {
    #[serde(flatten)]
    scalars: Stats,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    element: BTreeMap<Element, i32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    ailment: BTreeMap<Ailment, i32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    resistances: BTreeMap<Element, i32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    skills: BTreeMap<String, i32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    sockets: BTreeMap<u16, i32>,
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Stats, D::Error> {
    let base = BaseStats::deserialize(d)?;
    let mut stats = base.scalars;
    if stats.contains_key(&Stat::Name) || stats.contains_key(&Stat::Model) {
        return Err(serde::de::Error::custom("display target in base stats"));
    }
    stats.extend(base.element.into_iter().map(|(e, n)| (Stat::Element(e), n)));
    stats.extend(base.ailment.into_iter().map(|(a, n)| (Stat::Ailment(a), n)));
    stats.extend(
        base.resistances
            .into_iter()
            .map(|(e, n)| (Stat::Resistance(e), n)),
    );
    stats.extend(base.skills.into_iter().map(|(id, n)| (Stat::Skill(id), n)));
    stats.extend(
        base.sockets
            .into_iter()
            .map(|(id, n)| (Stat::SocketLevel(id), n)),
    );
    Ok(stats)
}

pub(crate) fn serialize<S: Serializer>(stats: &Stats, s: S) -> Result<S::Ok, S::Error> {
    let mut base = BaseStats::default();
    for (stat, &n) in stats {
        match stat {
            Stat::Attack | Stat::Defense | Stat::Affinity => base.scalars.insert(stat.clone(), n),
            Stat::Element(e) => base.element.insert(*e, n),
            Stat::Ailment(a) => base.ailment.insert(*a, n),
            Stat::Resistance(e) => base.resistances.insert(*e, n),
            Stat::Skill(id) => base.skills.insert(id.clone(), n),
            Stat::SocketLevel(id) => base.sockets.insert(*id, n),
            Stat::Feature(_) | Stat::Name | Stat::Model => {
                return Err(serde::ser::Error::custom(
                    "non-numeric target in base stats",
                ));
            }
        };
    }
    base.serialize(s)
}
