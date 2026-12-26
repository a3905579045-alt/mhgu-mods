//! Read-only fitting and transaction previews share the same selected row.
use super::*;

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
            SetMenu | Sets if !session.saved()?.loadouts.is_empty() => {
                Some(Command::Apply(self.parent(Sets)))
            }
            Record => Some(Command::Remember(self.name.clone())),
            Workshop(..) if self.selected()?.recipe().is_none() => {
                Some(Command::Equip(self.selected()?.gear?))
            }
            Traits(id) if !matches!(self.selected()?.intent, Intent::Commit(_)) => {
                Some(Command::Equip(id))
            }
            Armor => Some(Command::ArmorAppearances(self.draft.clone())),
            Fitting | ArmorPresets | ArmorMenu(_) => {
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
        self.refresh_preview(session);
        self.refresh_skills(session, catalog);
        self.refresh_category(session, catalog);
    }
    pub(super) fn refresh_preview(&mut self, session: &mut Session) {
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
                    .preview(request, &Game)
                    .ok()
                    .and_then(|p| p.snapshot().cloned());
            }
            if self.view() == ForgeArmor
                && let Command::Forge { recipe, .. } = &cmd
            {
                self.display = session.inspect_armor(recipe).ok();
            }
            match session.preview(cmd, &Game) {
                Ok(p) => {
                    if p.item().is_some()
                        && matches!(self.view(), Workshop(..) | Modify(..) | Craft(_) | Tree(_))
                    {
                        self.display = session.fitting_snapshot(&p).ok();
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
        if matches!(self.view(), Tree(_))
            && self.display.is_none()
            && let Some(node) = self.tree.graph.nodes.get(self.current.index)
        {
            self.display = session
                .inspect_weapon(&node.equipment, node.level, self.inspected_copy())
                .ok();
        }
    }
}
