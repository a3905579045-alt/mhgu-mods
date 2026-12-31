//! Read-only fitting and transaction previews share the same selected row.
use super::*;
use equipment_newtype_core::view::Row;

impl Panels {
    pub(super) fn matching_preset(&self, save: &Save, parts: &ArmorAppearances) -> Option<usize> {
        self.draft_preset
            .filter(|&i| save.armor_presets.get(i).is_some_and(|p| &p.parts == parts))
            .or_else(|| save.armor_presets.iter().position(|p| &p.parts == parts))
    }

    pub(super) fn fitting_preset(&self) -> Option<usize> {
        match self.selected().map(|row| &row.intent) {
            Some(Intent::Go(ArmorMenu(i))) => Some(*i),
            Some(Intent::Commit(Command::SaveArmorPreset { .. })) => None,
            _ => match self.view() {
                ArmorMenu(i) => Some(i),
                _ => None,
            },
        }
    }

    pub(super) fn fitting_parts<'a>(&'a self, save: &'a Save) -> &'a ArmorAppearances {
        if let Some(Intent::Wear(parts)) = self.selected().map(|row| &row.intent) {
            return parts;
        }
        self.fitting_preset()
            .and_then(|i| save.armor_presets.get(i))
            .map_or(&self.draft, |p| &p.parts)
    }

    pub(super) fn plan(&self, session: &Session) -> Option<Command> {
        match self.view() {
            Box => self.selected().and_then(|r| r.gear).map(Command::Equip),
            BoxMenu => {
                if let Some(Intent::Commit(cmd)) = self.selected().map(|r| &r.intent) {
                    return Some(cmd.clone());
                }
                self.box_item.map(Command::Equip)
            }
            SetMenu => {
                if let Some(Intent::Commit(cmd)) = self.selected().map(|r| &r.intent) {
                    return Some(cmd.clone());
                }
                (!session.saved()?.loadouts.is_empty()).then(|| Command::Apply(self.parent(Sets)))
            }
            Sets if !session.saved()?.loadouts.is_empty() => {
                Some(Command::Apply(self.parent(Sets)))
            }
            Record => Some(Command::Remember(self.name.clone())),
            Workshop(..) if self.selected()?.recipe().is_none() => {
                Some(Command::Equip(self.selected()?.gear?))
            }
            AugmentGroups(id) | Traits(id)
                if !matches!(self.selected()?.intent, Intent::Commit(_)) =>
            {
                Some(Command::Equip(id))
            }
            Armor => Some(Command::ArmorAppearances(self.draft.clone())),
            Fitting | ArmorSets | ArmorPresets | ArmorMenu(_) => {
                if let Intent::Commit(cmd) = &self.selected()?.intent {
                    return Some(cmd.clone());
                }
                Some(Command::ArmorAppearances(
                    self.fitting_parts(session.saved()?).clone(),
                ))
            }
            _ => match &self.selected()?.intent {
                Intent::Commit(c) => Some(c.clone()),
                _ => None,
            },
        }
    }
    pub(super) fn refresh(&mut self, session: &mut Session, catalog: &Catalog) {
        self.refresh_preview(session, catalog);
        self.changes = self.preview_changes(session, catalog);
        self.refresh_skills(session, catalog);
    }
    fn preview_changes(&self, session: &mut Session, catalog: &Catalog) -> Vec<Row> {
        if !matches!(self.view(), Workshop(..) | Modify(..) | Craft(_)) {
            return Vec::new();
        }
        let Some((id, next)) = self.preview.as_ref().and_then(Preview::item) else {
            return Vec::new();
        };
        let old = session.panel(id).ok();
        let mut rows = old.as_deref().map_or_else(Vec::new, |panel| {
            crate::features::rows(catalog, next, Some(panel))
        });
        let removed = old
            .iter()
            .flat_map(|p| p.stats.keys())
            .filter(|key| !next.stats.contains_key(*key));
        for stat in next.stats.keys().chain(removed) {
            let previous = old
                .as_ref()
                .and_then(|p| p.stats.get(stat))
                .copied()
                .unwrap_or_default();
            let n = next.stats.get(stat).copied().unwrap_or_default();
            if n == previous {
                continue;
            }
            let label = match stat {
                Stat::Skill(id) => skill_name(catalog, id).into(),
                _ => stat_name(stat),
            };
            rows.push(if old.is_some() {
                Row::change(label, previous, n)
            } else {
                Row::Text(format!("{label}  {n}"))
            });
        }
        rows
    }

    fn refresh_preview(&mut self, session: &mut Session, catalog: &Catalog) {
        self.preview = None;
        self.display = None;
        self.problem = None;
        self.detail_page = 0;
        self.native = if self.view() == System && self.current.index == 0 && !self.limited {
            host::native_status()
        } else {
            None
        };
        session.cancel();
        if matches!(self.view(), Tree(_)) {
            self.bind_tree_offer();
        }
        if let Some(cmd) = self.plan(session) {
            if matches!(cmd, Command::Switch(s) if s==session.active()) {
                return;
            }
            // Management commands never apply a look. Preview the selected
            // combination for deletion and the replacement draft for overwrite.
            if matches!(self.view(), ArmorMenu(_))
                && matches!(
                    cmd,
                    Command::SaveArmorPreset { .. } | Command::DeleteArmorPreset(_)
                )
                && let Some(save) = session.saved()
            {
                let request = Command::ArmorAppearances(self.fitting_parts(save).clone());
                self.display = session
                    .preview(request, &self.game)
                    .ok()
                    .and_then(|p| p.snapshot().cloned());
            }
            if self.view() == ForgeArmor
                && let Command::Forge { recipe, .. } = &cmd
            {
                if self.armor_set_tryon
                    && let Some((row, _)) = self.armor_grid.position(self.current.index)
                {
                    let recipes: Vec<&str> = self.armor_grid.lines[row]
                        .cells
                        .iter()
                        .flatten()
                        .filter_map(|cell| self.rows.get(cell.index)?.recipe())
                        .collect();
                    self.display = session.inspect_armor_set(&recipes, &self.game).ok();
                } else {
                    self.display = session.inspect_armor(recipe, &self.game).ok();
                }
            }
            if matches!(self.view(), SetMenu)
                && matches!(
                    cmd,
                    Command::OverwritePreset { .. } | Command::DeletePreset(_)
                )
            {
                self.display = session.preset_snapshot(self.parent(Sets)).ok();
            }
            if matches!(self.view(), BoxMenu)
                && matches!(cmd, Command::SellEquipment(_) | Command::ClearSockets(_))
                && let Some(id) = self.box_item
            {
                self.display = session
                    .preview(Command::Equip(id), &self.game)
                    .ok()
                    .and_then(|p| p.snapshot().cloned());
            }
            match session.preview(cmd, &self.game) {
                Ok(p) => {
                    if p.item().is_some()
                        && matches!(self.view(), Workshop(..) | Modify(..) | Craft(_) | Tree(_))
                    {
                        self.display = session.fitting_snapshot(&p, &self.game).ok();
                    }
                    self.preview = Some(p);
                }
                Err(message) => {
                    if matches!(self.view(), Sets | SetMenu) {
                        self.display = session.preset_snapshot(self.parent(Sets)).ok();
                    }
                    self.problem = Some(message);
                }
            }
        }
        if self.display.is_none() {
            let weapon = match self.view() {
                Tree(_) => self
                    .tree
                    .graph
                    .nodes
                    .get(self.current.index)
                    .map(|node| &node.equipment),
                Craft(Category::Weapon { .. }) => {
                    self.selected().and_then(Entry::recipe).and_then(|key| {
                        match &catalog.recipes.get(key)?.product {
                            Product::Craft { equipment } => Some(equipment),
                            _ => None,
                        }
                    })
                }
                _ => None,
            };
            if let Some(key) = weapon {
                self.display = session
                    .inspect_node(key, self.inspected_copy(), &self.game)
                    .ok();
            }
        }
    }
}
