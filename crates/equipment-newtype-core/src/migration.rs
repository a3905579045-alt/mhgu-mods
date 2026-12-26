//! Explicit, scoped content migrations. Ordinary balance edits never rewrite earned values.
use crate::{
    Result,
    character::{Save, Sockets, grant},
    content::{Catalog, Table},
    stat::{Modifier, Stat},
};
use alloc::{collections::BTreeMap, format, string::String, vec::Vec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Migration {
    pub from: u32,
    pub to: u32,
    pub equipment: Table<Changes>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Changes {
    /// None explicitly retires the old ID. Omitted IDs stay unchanged.
    pub sockets: BTreeMap<u16, Option<u16>>,
    pub skills: Table<Option<String>>,
}

impl Changes {
    fn remap(&self, mods: &mut Vec<Modifier>) {
        mods.retain_mut(|m| match &mut m.stat {
            Stat::SocketLevel(id) => match self.sockets.get(id) {
                Some(None) => false,
                Some(Some(next)) => {
                    *id = *next;
                    true
                }
                None => true,
            },
            Stat::Skill(id) => match self.skills.get(id) {
                Some(None) => false,
                Some(Some(next)) => {
                    id.clone_from(next);
                    true
                }
                None => true,
            },
            _ => true,
        });
    }

    fn sockets(&self, old: Sockets, preset: bool) -> Result<(Sockets, Vec<String>)> {
        let mut next = Sockets::new();
        let mut returned = Vec::new();
        for (id, jewel) in old {
            // A retired slot in a preset stays visible as incompatible. It owns no gem.
            let new = match self.sockets.get(&id) {
                Some(Some(new)) => *new,
                Some(None) if !preset => {
                    returned.push(jewel);
                    continue;
                }
                _ => id,
            };
            if new == 0 || next.insert(new, jewel).is_some() {
                return Err(format!("ambiguous socket mapping {id} -> {new}"));
            }
        }
        Ok((next, returned))
    }
}

impl Catalog {
    pub(crate) fn validate_migrations(&self) -> Result<()> {
        for (key, steps) in &self.migrations {
            let mut version = 0;
            for step in steps {
                if step.from != version || step.to <= step.from || step.equipment.is_empty() {
                    return Err(format!("invalid migration chain {key}"));
                }
                version = step.to;
                for (name, change) in &step.equipment {
                    if !self.equipment.contains_key(name)
                        || change.sockets.contains_key(&0)
                        || change.sockets.values().any(|id| *id == Some(0))
                        || change
                            .skills
                            .values()
                            .flatten()
                            .any(|id| !self.skills.contains_key(id))
                    {
                        return Err(format!("invalid migration {key}: {name}"));
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn current_versions(&self) -> Table<u32> {
        self.migrations
            .iter()
            .filter_map(|(ns, steps)| Some((ns.clone(), steps.last()?.to)))
            .collect()
    }

    /// Return a fully validated replacement or leave the input untouched. Resolve final
    /// capacity after the entire chain, so intermediate schemas cannot refund an item twice.
    pub fn migrate(&self, original: &Save) -> Result<Option<Save>> {
        let mut candidate = None;
        let mut changed = alloc::collections::BTreeSet::new();
        for (ns, steps) in &self.migrations {
            let mut version = original.migrations.get(ns).copied().unwrap_or_default();
            if steps.last().is_some_and(|last| version > last.to) {
                return Err(format!("newer migration version for {ns}"));
            }
            for step in steps {
                if version >= step.to {
                    continue;
                }
                if version != step.from {
                    return Err(format!("missing migration for {ns} v{version}"));
                }
                let save = candidate.get_or_insert_with(|| original.clone());
                for (&id, item) in &mut save.instances {
                    let Some(change) = step.equipment.get(&item.equipment) else {
                        continue;
                    };
                    changed.insert(id);
                    change.remap(&mut item.modifiers);
                    change.remap(&mut item.augment);
                    item.tuning.retain(|_, mods| {
                        change.remap(mods);
                        !mods.is_empty()
                    });
                    let (sockets, refund) =
                        change.sockets(core::mem::take(&mut item.sockets), false)?;
                    item.sockets = sockets;
                    for jewel in refund {
                        grant(&mut save.decorations, &jewel)?;
                    }
                    for preset in &mut save.loadouts {
                        if let Some(row) = preset.sockets.get_mut(&id) {
                            *row = change.sockets(core::mem::take(row), true)?.0;
                        }
                    }
                }
                version = step.to;
                save.migrations.insert(ns.clone(), version);
            }
        }
        let Some(mut save) = candidate else {
            return Ok(None);
        };
        for id in changed {
            let item = save
                .instances
                .get_mut(&id)
                .ok_or("missing migration target")?;
            let panel = self.panel(item)?;
            for (socket, jewel) in core::mem::take(&mut item.sockets) {
                if self.fits(item, &panel, socket, &jewel)? {
                    item.sockets.insert(socket, jewel);
                } else {
                    grant(&mut save.decorations, &jewel)?;
                }
            }
        }
        save.validate(original.character_id)?;
        Ok(Some(save))
    }
}
