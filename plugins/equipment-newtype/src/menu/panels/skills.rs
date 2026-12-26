//! The displayed source names and the links between the two panes come
//! from the same immutable equipment snapshot.
use super::{rows::equipment_name, *};
use equipment_newtype_core::loadout::Contributor;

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
    parts: u8,
}

impl SkillRow {
    pub(super) fn contributed_by(&self, part: usize) -> bool {
        self.parts & (1 << part) != 0
    }
}

fn skill_rows(
    catalog: &Catalog,
    save: Option<&Save>,
    before: Option<&Snapshot>,
    s: &Snapshot,
) -> Vec<SkillRow> {
    let mut out = Vec::new();
    let name = |id: &Id| {
        save.and_then(|s| s.instances.get(id)).map_or_else(
            || format!("#{id}"),
            |item| equipment_name(catalog, &item.equipment).into(),
        )
    };
    // Resolve through the actual outfit, including preview sockets and
    // presets. Neither the localized label nor the displayed skin is a key.
    let part = |id: Id| {
        SLOTS
            .iter()
            .position(|slot| s.outfit.equipped.get(slot) == Some(&id))
            .map_or(0, |i| 1u8 << i)
    };
    let members = |series: &str| {
        let Some(set) = catalog.series.get(series) else {
            return 0;
        };
        s.outfit
            .equipped
            .values()
            .filter_map(|id| save?.instances.get(id))
            .filter(|gear| set.members.contains(&gear.equipment))
            .fold(0, |mask, gear| mask | part(gear.id))
    };
    for (key, state) in &s.skills {
        if state
            .contributions
            .iter()
            .all(|(src, _)| matches!(src, Contributor::Set(..)))
        {
            continue;
        }
        let Some(skill) = catalog.skills.get(key) else {
            continue;
        };
        let prev = before
            .map(|b| b.skills.get(key).map_or(0, |s| s.active))
            .unwrap_or(state.active);
        let description = skill
            .levels
            .range(..=state.active)
            .next_back()
            .map_or_else(String::new, |(_, r)| r.description.clone());
        let mut sources = Vec::new();
        let mut parts = 0;
        for (origin, level) in &state.contributions {
            parts |= match origin {
                Contributor::Item(id) | Contributor::Decoration(id, _) => part(*id),
                Contributor::Set(series, _) => members(series),
            };
            sources.push(match origin {
                Contributor::Item(id) => format!("{} +{level}", name(id)),
                Contributor::Decoration(id, n) => format!("{} 第{n}孔 +{level}", name(id)),
                Contributor::Set(k, n) => format!(
                    "{} {n}件 +{level}",
                    catalog.series.get(k).map_or(k, |set| &set.name)
                ),
            });
        }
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
            parts,
        });
    }
    if let Some(previous) = before {
        for (k, old) in &previous.skills {
            if !s.skills.contains_key(k)
                && old
                    .contributions
                    .iter()
                    .any(|(src, _)| !matches!(src, Contributor::Set(..)))
            {
                out.push(SkillRow {
                    key: k.clone(),
                    title: skill_name(catalog, k).into(),
                    value: format!("Lv.{} → 0", old.active),
                    description: String::new(),
                    source: String::new(),
                    series: false,
                    active: false,
                    changed: true,
                    parts: 0,
                });
            }
        }
    }
    for (id, set) in &catalog.series {
        let count = s.counts.get(id).copied().unwrap_or(0);
        let prev = before
            .map(|b| b.counts.get(id).copied().unwrap_or(0))
            .unwrap_or(count);
        for (&min, bonus) in &set.bonuses {
            if count < min && prev < min {
                continue;
            }
            let source = s
                .outfit
                .equipped
                .values()
                .filter_map(|i| save?.instances.get(i))
                .filter(|p| set.members.contains(&p.equipment))
                .map(|p| equipment_name(catalog, &p.equipment))
                .collect::<Vec<_>>()
                .join("、");
            out.push(SkillRow {
                key: id.clone(),
                title: bonus.name.clone(),
                value: format!("{} {count}/{min}", set.name),
                description: bonus.description.clone(),
                source,
                series: true,
                active: count >= min,
                changed: (count >= min) != (prev >= min),
                parts: members(id),
            });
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
            for (&level, reward) in &skill.levels {
                rows.push(SkillRow {
                    title: skill_name(catalog, key).into(),
                    value: format!("Lv.{level}"),
                    description: reward.description.clone(),
                    active: i32::from(level) == points,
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
                let before = matches!(view, Replace | Jewels)
                    .then(|| session.snapshot())
                    .flatten();
                self.snapshot(session)
                    .map(|s| skill_rows(catalog, session.saved(), before, s))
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
