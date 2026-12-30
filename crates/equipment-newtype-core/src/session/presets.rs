//! Preset inspection and application share socket refunds and shortage accounting.
use super::*;

/// Resolve the saved plan on copies. A temporarily downgraded socket may
/// become usable again after the player restores an augmentation.
pub(super) fn preset_items(
    save: &Save,
    preset: &Preset,
    catalog: &Catalog,
    panels: &mut Panels,
) -> Result<(BTreeMap<Id, Instance>, usize)> {
    let mut items = BTreeMap::new();
    let mut skipped = 0;
    for &id in preset.outfit.equipped.values() {
        let mut item = save
            .instances
            .get(&id)
            .ok_or("missing preset item")?
            .clone();
        item.sockets = preset.sockets.get(&id).cloned().unwrap_or_default();
        skipped += detach_stale_jewels(catalog, panels, &mut item).len();
        items.insert(id, item);
    }
    Ok((items, skipped))
}

/// Return changed balances and shortages only. Browsing a preset needn't copy the whole box.
/// Net the target instances' refunds and costs before checking the u32 stack limit.
pub(super) fn preset_balances(
    save: &Save,
    items: &BTreeMap<Id, Instance>,
) -> Result<(Counts, Counts)> {
    let mut changes = BTreeMap::<&str, i64>::new();
    for (id, target) in items {
        let item = save.instances.get(id).ok_or("missing preset item")?;
        for jewel in item.sockets.values() {
            *changes.entry(jewel).or_default() += 1;
        }
        for jewel in target.sockets.values() {
            *changes.entry(jewel).or_default() -= 1;
        }
    }
    let mut changed = Counts::new();
    let mut missing = Counts::new();
    for (jewel, change) in changes {
        if change == 0 {
            continue;
        }
        let next = i64::from(save.decorations.get(jewel).copied().unwrap_or(0)) + change;
        let count = u32::try_from(next.unsigned_abs()).map_err(|_| "decoration count overflow")?;
        let target = if next < 0 { &mut missing } else { &mut changed };
        target.insert(jewel.into(), count);
    }
    Ok((changed, missing))
}

impl Session {
    /// Read-only shortage report for the preset menu. Does not replace a live preview ticket.
    pub fn missing_decorations(&self, index: usize) -> Result<Counts> {
        if self.active() != System::Newtype {
            return Err("inactive equipment".into());
        }
        let save = self.saved().ok_or("no inventory")?;
        let preset = save.loadouts.get(index).ok_or("missing preset")?;
        let (items, _) = preset_items(save, preset, &self.catalog, &mut Panels::default())?;
        Ok(preset_balances(save, &items)?.1)
    }
    /// Display a preset even when it lacks loose jewels. This produces no confirmation ticket.
    pub fn preset_snapshot(&mut self, index: usize) -> Result<Snapshot> {
        if self.active() != System::Newtype {
            return Err("inactive equipment".into());
        }
        let save = self.save.as_ref().ok_or("no inventory")?;
        let preset = save.loadouts.get(index).ok_or("missing preset")?;
        let (items, _) = preset_items(save, preset, &self.catalog, &mut self.panels)?;
        Snapshot::build(
            &self.catalog,
            &preset.outfit,
            &save.armor_appearances,
            |id| items.get(&id),
            &mut self.panels,
        )
    }
}
