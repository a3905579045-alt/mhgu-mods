//! The displayed source names and the links between the two panes come
//! from the same immutable equipment snapshot.
use super::{rows::equipment_name, *};
use equipment_newtype_core::{content::Table, loadout::Contributor};

#[derive(Default)]
pub(super) struct SkillRow {
    pub(super) key: String,
    pub(super) title: String,
    pub(super) value: String,
    pub(super) description: String,
    pub(super) source: String,
    pub(super) series: bool,
    pub(super) active: bool,
    pub(super) changed: bool,
    pub(super) level: u16,
    pub(super) previous: u16,
    pub(super) max_level: u16,
    pub(super) overflow: u16,
    parts: u8,
}

impl SkillRow {
    pub(super) fn contributed_by(&self, part: usize) -> bool {
        self.parts & (1 << part) != 0
    }
}

pub(super) fn skill_max_level(catalog: &Catalog, id: &str, fallback: u16) -> u16 {
    catalog
        .skills
        .get(id)
        .and_then(|s| s.levels.keys().next_back().copied())
        .unwrap_or(fallback)
        .max(fallback)
        .max(1)
}

fn skill_description(
    catalog: &Catalog,
    counts: &Table<u16>,
    id: &str,
    level: u16,
) -> Option<String> {
    let skill = catalog.skills.get(id)?;
    let base = skill.levels.get(&level);
    Some(
        crate::series::skill_description(catalog, counts, id, level)
            .unwrap_or_else(|| base.map_or_else(String::new, |r| r.description.clone())),
    )
}

fn sort_skills(rows: &mut [SkillRow]) {
    rows.sort_by_key(|row| core::cmp::Reverse((row.level, row.level == row.max_level)));
}

pub(super) fn peer_rows(
    catalog: &Catalog,
    snapshot: &equipment_newtype_core::profile::EquipmentSnapshot,
) -> Vec<SkillRow> {
    let mut rows = Vec::new();
    for (id, &level) in &snapshot.skills {
        if level == 0 {
            continue;
        }
        rows.push(SkillRow {
            key: id.clone(),
            title: skill_name(catalog, id).into(),
            value: format!("Lv.{level}"),
            description: skill_description(catalog, &snapshot.series, id, level)
                .unwrap_or_default(),
            active: true,
            level,
            previous: level,
            max_level: skill_max_level(catalog, id, level),
            ..SkillRow::default()
        });
    }
    sort_skills(&mut rows);
    rows.extend(
        snapshot
            .series
            .iter()
            .filter_map(|(id, &count)| series_row(catalog, id, count, count)),
    );
    rows
}

fn series_row(catalog: &Catalog, id: &str, count: u16, prev: u16) -> Option<SkillRow> {
    let set = catalog.series.get(id)?;
    let active = set.active(count);
    let old = set.active(prev);
    let (min, bonus) = active.or(old)?;
    let max = *set.bonuses.keys().next_back()?;
    Some(SkillRow {
        key: id.into(),
        title: bonus.name.clone(),
        value: format!("{} {count}/{min}", set.name),
        description: bonus.description.clone(),
        series: true,
        active: active.is_some(),
        changed: active.map(|b| b.0) != old.map(|b| b.0),
        level: count.min(max),
        previous: prev.min(max),
        max_level: max,
        ..SkillRow::default()
    })
}

fn skill_rows(catalog: &Catalog, before: Option<&Snapshot>, s: &Snapshot) -> Vec<SkillRow> {
    let mut out = Vec::new();
    let name = |slot: &Slot| equipment_name(catalog, &s.definitions[slot]);
    let part = |slot: &Slot| {
        SLOTS
            .iter()
            .position(|key| key == slot)
            .map_or(0, |i| 1u8 << i)
    };
    let members = |series: &str| {
        let set = &catalog.series[series];
        s.definitions
            .iter()
            .filter_map(move |(slot, key)| set.members.contains(key).then_some(slot))
    };
    let parts_of = |series: &str| members(series).fold(0, |mask, slot| mask | part(slot));
    for (key, state) in &s.skills {
        if !state.has_equipment_source() {
            continue;
        }
        let Some(description) = skill_description(catalog, &s.counts, key, state.active) else {
            continue;
        };
        let prev = before
            .map(|b| b.skills.get(key).map_or(0, |s| s.active))
            .unwrap_or(state.active);
        let mut sources = Vec::new();
        let mut parts = 0;
        for (origin, level) in &state.contributions {
            sources.push(match origin {
                Contributor::Item(slot) => {
                    parts |= part(slot);
                    format!("{} +{level}", name(slot))
                }
                Contributor::Decoration(slot, n) => {
                    parts |= part(slot);
                    format!("{} 第{n}孔 +{level}", name(slot))
                }
                Contributor::Set(k, n) => {
                    parts |= parts_of(k);
                    format!("{} {n}件 +{level}", catalog.series[k].name)
                }
            });
        }
        let max_level = skill_max_level(catalog, key, state.cap.max(state.active));
        let overflow = (state.raw.min(u32::from(u16::MAX)) as u16).saturating_sub(max_level);
        out.push(SkillRow {
            key: key.clone(),
            title: skill_name(catalog, key).into(),
            value: if prev == state.active {
                format!("Lv.{}", state.active)
            } else {
                format!("Lv.{prev} → {}", state.active)
            },
            description,
            source: sources.join(" · "),
            series: false,
            active: state.active != 0,
            changed: prev != state.active,
            level: state.active,
            previous: prev,
            max_level,
            overflow,
            parts,
        });
    }
    sort_skills(&mut out);
    if let Some(previous) = before {
        let prev_name = |slot: &Slot| equipment_name(catalog, &previous.definitions[slot]);
        let prev_parts_of = |series: &str| {
            let set = &catalog.series[series];
            previous
                .definitions
                .iter()
                .filter_map(move |(slot, key)| set.members.contains(key).then_some(slot))
                .fold(0, |mask, slot| mask | part(slot))
        };
        for (k, old) in &previous.skills {
            if !s.skills.contains_key(k)
                && old
                    .contributions
                    .iter()
                    .any(|(src, _)| !matches!(src, Contributor::Set(..)))
            {
                let max_level = skill_max_level(catalog, k, old.cap.max(old.active));
                let description = catalog
                    .skills
                    .get(k)
                    .and_then(|sk| sk.levels.get(&old.active))
                    .map_or_else(String::new, |r| r.description.clone());
                let mut sources = Vec::new();
                let mut parts = 0;
                for (origin, level) in &old.contributions {
                    sources.push(match origin {
                        Contributor::Item(slot) => {
                            parts |= part(slot);
                            format!("{} +{level}", prev_name(slot))
                        }
                        Contributor::Decoration(slot, n) => {
                            parts |= part(slot);
                            format!("{} 第{n}孔 +{level}", prev_name(slot))
                        }
                        Contributor::Set(sk, n) => {
                            parts |= prev_parts_of(sk);
                            format!("{} {n}件 +{level}", catalog.series[sk].name)
                        }
                    });
                }
                out.push(SkillRow {
                    key: k.clone(),
                    title: skill_name(catalog, k).into(),
                    value: format!("Lv.{} → 0", old.active),
                    description,
                    source: sources.join(" · "),
                    series: false,
                    active: false,
                    changed: true,
                    level: 0,
                    previous: old.active,
                    max_level,
                    overflow: 0,
                    parts,
                });
            }
        }
    }
    for id in catalog.series.keys() {
        let count = s.counts.get(id).copied().unwrap_or(0);
        let prev = before
            .map(|b| b.counts.get(id).copied().unwrap_or(0))
            .unwrap_or(count);
        if let Some(mut row) = series_row(catalog, id, count, prev) {
            row.source = members(id).map(name).collect::<Vec<_>>().join("、");
            row.parts = parts_of(id);
            out.push(row);
        }
    }
    out
}

fn jewel_levels(catalog: &Catalog, jewel: &Decoration) -> Vec<SkillRow> {
    let mut rows = Vec::new();
    for (stat, &points) in &jewel.stats {
        if let Stat::Skill(key) = stat
            && let Some(skill) = catalog.skills.get(key)
        {
            let max_level = skill_max_level(catalog, key, points.max(1) as u16);
            for (&level, reward) in &skill.levels {
                rows.push(SkillRow {
                    key: key.clone(),
                    title: skill_name(catalog, key).into(),
                    value: format!("Lv.{level}"),
                    description: reward.description.clone(),
                    active: i32::from(level) == points,
                    level,
                    previous: level,
                    max_level,
                    ..SkillRow::default()
                });
            }
        }
    }
    rows
}

impl Panels {
    pub(super) fn refresh_skills(&mut self, session: &Session, catalog: &Catalog) {
        let view = self.view();
        if matches!(view, Categories(_)) {
            self.skill_rows.clear();
            return;
        }
        let jewel = self
            .selected()
            .and_then(|r| r.jewel.as_ref())
            .and_then(|key| catalog.decorations.get(key));
        let rows = match view {
            Stock => jewel
                .map(|gem| jewel_levels(catalog, gem))
                .unwrap_or_default(),
            Equipment | Status | Replace | Slots | Jewels | Actions | Sets | SetMenu | Record
            | System => {
                let before = (matches!(view, Replace | Jewels) || self.removing().is_some())
                    .then(|| session.snapshot())
                    .flatten();
                self.snapshot(session)
                    .map(|s| skill_rows(catalog, before, s))
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        };
        self.current.right_index = match view {
            Jewels if !self.current.on_right => rows
                .iter()
                .position(|r| {
                    jewel.is_some_and(|j| {
                        j.stats
                            .keys()
                            .any(|k| matches!(k,Stat::Skill(id) if *id==r.key))
                    })
                })
                .or_else(|| rows.iter().position(|r| r.changed))
                .unwrap_or_default(),
            Replace if !self.current.on_right => {
                rows.iter().position(|r| r.changed).unwrap_or_default()
            }
            Stock if !self.current.on_right => {
                rows.iter().position(|row| row.active).unwrap_or_default()
            }
            _ => self.current.right_index.min(rows.len().saturating_sub(1)),
        };
        if rows.is_empty() && view != Status {
            self.current.on_right = false;
            self.current.sources = false;
        }
        self.skill_rows = rows;
    }

    pub(super) fn shows_source(&self, part: usize) -> bool {
        self.current.on_right
            && self.current.sources
            && self
                .skill_rows
                .get(self.current.right_index)
                .is_some_and(|r| r.contributed_by(part))
    }
}
