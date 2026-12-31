//! Build only the delta against the current save. No live inventory writes are
//! available here. Only Session::confirm receives a mutable World.
use super::*;
use crate::character::Outfit;

mod smithy;

pub(super) struct Draft<'a> {
    save: &'a Save,
    catalog: &'a Catalog,
    panels: &'a mut Panels,
    previous: &'a Option<Arc<Snapshot>>,
    request: &'a mut Preview,
    outfit: Outfit,
}

impl<'a> Draft<'a> {
    pub(super) fn new(
        save: &'a Save,
        catalog: &'a Catalog,
        panels: &'a mut Panels,
        previous: &'a Option<Arc<Snapshot>>,
        request: &'a mut Preview,
    ) -> Self {
        Self {
            save,
            catalog,
            panels,
            previous,
            request,
            outfit: save.outfit.clone(),
        }
    }

    fn item(&self, id: Id) -> Result<&'a Instance> {
        self.save
            .instances
            .get(&id)
            .ok_or_else(|| format!("找不到装备 #{id:02}"))
    }

    pub(super) fn prepare(mut self, command: Command, world: &impl World) -> Result<()> {
        match command {
            Command::Switch(_) => {}
            Command::Equip(id) => {
                let def = self.catalog.definition(self.item(id)?)?;
                self.outfit
                    .equip(id, def, self.previous.as_deref(), world)?;
            }
            Command::Unequip(id) => {
                let slot = self.catalog.definition(self.item(id)?)?.slot;
                if slot == Slot::Weapon {
                    return Err("武器只能更换".into());
                }
                if self.outfit.equipped.get(&slot) != Some(&id) {
                    return Err("未穿戴这件装备".into());
                }
                self.outfit.equipped.remove(&slot);
            }
            Command::Forge { recipe, target } => self.forge(&recipe, target, world)?,
            Command::Socket {
                item,
                socket,
                jewel,
            } => self.socket(item, socket, jewel)?,
            Command::ClearSockets(target) => self.clear_sockets(target)?,
            Command::Apply(index) => self.apply_preset(index)?,
            Command::Remember(name) => self.remember(name)?,
            Command::OverwritePreset { index, name } => self.overwrite_preset(index, name)?,
            Command::RenamePreset { index, name } => self.rename_preset(index, name)?,
            Command::DeletePreset(index) => self.delete_preset(index)?,
            Command::SaveArmorPreset { index, preset } => self.save_armor_preset(index, preset)?,
            Command::SetString {
                item,
                group,
                stat,
                value,
            } => {
                let mut edited = self.item(item)?.clone();
                // Clearing leaves no operation for panel resolution to check.
                if value.is_none() {
                    self.catalog.check_text_target(&edited, &stat)?;
                }
                if !edited.set_text(&group, stat, value) {
                    return Err("字符串目标、内容或分组无效".into());
                }
                self.stage_item(edited, None, world)?;
            }
            Command::WeaponAppearance {
                item: id,
                definition,
            } => {
                self.request
                    .patch
                    .weapon_appearance(self.catalog, self.item(id)?, definition)?;
            }
            Command::DeleteArmorPreset(i) => {
                if i >= self.save.armor_presets.len() {
                    return Err("找不到幻化组合".into());
                }
                self.request.patch.armor_edit = Some(ArmorEdit::Delete(i));
            }
            Command::ArmorAppearances(looks) => {
                self.request.patch.armor_appearances = Some(looks);
            }
            Command::Appearance { slot, definition } => {
                if slot == Slot::Weapon {
                    let id = *self.outfit.equipped.get(&slot).ok_or("empty slot")?;
                    self.request.patch.weapon_appearance(
                        self.catalog,
                        self.item(id)?,
                        definition,
                    )?;
                } else if slot.is_armor() {
                    let mut looks = self.save.armor_appearances.clone();
                    if let Some(name) = definition {
                        looks.insert(slot, name);
                    } else {
                        looks.remove(&slot);
                    }
                    self.request.patch.armor_appearances = Some(looks);
                } else {
                    return Err("护石没有幻化位".into());
                }
            }
            Command::Style { style, arts, sp } => {
                self.outfit.style = style;
                self.outfit.arts = arts;
                self.outfit.sp = sp;
            }
            Command::SellDecoration { jewel, quantity } => {
                let available = self.save.decorations.get(&jewel).copied().unwrap_or(0);
                let price = sale_value(self.catalog, &jewel, quantity, available)?;
                let proceeds = sale_proceeds(price, world)?;
                self.request.sale = Some(Sale::Decoration {
                    jewel,
                    quantity,
                    proceeds,
                });
            }
            Command::SellEquipment(id) => {
                if self.save.outfit.equipped.values().any(|&worn| worn == id) {
                    return Err("无法出售正在穿戴的装备".into());
                }
                let instance = self.item(id)?;
                let price = self.catalog.equipment_sell_price(&instance.equipment);
                let proceeds = sale_proceeds(price, world)?;
                let stock = self.request.patch.stock(self.save);
                for (&hole, jewel) in &instance.sockets {
                    grant(stock, jewel)?;
                    self.request.returned.push((id, hole, jewel.clone()));
                }
                let affected_loadouts = self
                    .save
                    .loadouts
                    .iter()
                    .filter(|p| p.outfit.equipped.values().any(|&v| v == id))
                    .count();
                self.request.sale = Some(Sale::Equipment {
                    item: id,
                    proceeds,
                    affected_loadouts,
                });
            }
        }
        self.build_snapshot()?;
        self.validate_style(world)
    }

    fn socket(&mut self, id: Id, socket: u16, jewel: Option<String>) -> Result<()> {
        let mut edited = self.item(id)?.clone();
        let panel = self.panels.get(self.catalog, &edited)?;
        if panel.socket(socket).is_none() {
            return Err("孔位已失效".into());
        }
        let stock = self.request.patch.stock(self.save);
        if let Some(old) = edited.sockets.remove(&socket) {
            grant(stock, &old)?;
        }
        if let Some(new) = jewel {
            if !self.catalog.fits(&edited, &panel, socket, &new)? {
                return Err("珠子与孔位不符".into());
            }
            take(stock, &new)?;
            edited.sockets.insert(socket, new);
        }
        self.request.patch.edited.insert(id, edited);
        Ok(())
    }

    fn clear_sockets(&mut self, target: Option<Id>) -> Result<()> {
        let ids: Vec<Id> = match target {
            Some(id) => alloc::vec![id],
            None => self.outfit.equipped.values().copied().collect(),
        };
        let mut removed = false;
        for id in ids {
            let mut edited = self.item(id)?.clone();
            if edited.sockets.is_empty() {
                continue;
            }
            let sockets = core::mem::take(&mut edited.sockets);
            let stock = self.request.patch.stock(self.save);
            for (hole, jewel) in sockets {
                grant(stock, &jewel)?;
                self.request.returned.push((id, hole, jewel));
            }
            self.request.patch.edited.insert(id, edited);
            removed = true;
        }
        if !removed {
            return Err("没有已镶嵌的装饰品".into());
        }
        Ok(())
    }

    fn build_preset(&self, name: String) -> Result<Preset> {
        let trimmed = name.trim();
        if !crate::character::valid_name(trimmed) {
            return Err("empty preset name".into());
        }
        let mut sockets = BTreeMap::new();
        for &id in self.outfit.equipped.values() {
            sockets.insert(id, self.item(id)?.sockets.clone());
        }
        Ok(Preset {
            name,
            outfit: self.outfit.clone(),
            sockets,
        })
    }

    fn remember(&mut self, name: String) -> Result<()> {
        let preset = self.build_preset(name)?;
        self.request.patch.loadout_edit = Some(LoadoutEdit::Append(preset));
        Ok(())
    }

    fn overwrite_preset(&mut self, index: usize, name: Option<String>) -> Result<()> {
        let existing = self.save.loadouts.get(index).ok_or("找不到装备组合")?;
        let name = name.unwrap_or_else(|| existing.name.clone());
        let preset = self.build_preset(name)?;
        self.request.patch.loadout_edit = Some(LoadoutEdit::Replace(index, preset));
        Ok(())
    }

    fn rename_preset(&mut self, index: usize, name: String) -> Result<()> {
        if index >= self.save.loadouts.len() {
            return Err("找不到装备组合".into());
        }
        let trimmed = name.trim();
        if !crate::character::valid_name(trimmed) {
            return Err("组合名称无效".into());
        }
        self.request.patch.loadout_edit = Some(LoadoutEdit::Rename(index, trimmed.into()));
        Ok(())
    }

    fn delete_preset(&mut self, index: usize) -> Result<()> {
        if index >= self.save.loadouts.len() {
            return Err("找不到装备组合".into());
        }
        self.request.patch.loadout_edit = Some(LoadoutEdit::Delete(index));
        Ok(())
    }

    fn save_armor_preset(&mut self, index: Option<usize>, preset: ArmorPreset) -> Result<()> {
        preset.validate()?;
        if !preset
            .parts
            .values()
            .all(|key| self.save.instances.values().any(|i| i.equipment == *key))
        {
            return Err("尚未持有该外观".into());
        }
        self.request.patch.armor_edit = Some(match index {
            None => ArmorEdit::Append(preset),
            Some(i) if i < self.save.armor_presets.len() => ArmorEdit::Replace(i, preset),
            _ => return Err("找不到幻化组合".into()),
        });
        Ok(())
    }

    fn apply_preset(&mut self, index: usize) -> Result<()> {
        let preset = self.save.loadouts.get(index).ok_or("missing preset")?;
        self.outfit = preset.outfit.clone();
        let (items, skipped) = preset_items(self.save, preset, self.catalog, self.panels)?;
        let (changed, missing) = preset_balances(self.save, &items)?;
        if let Some((id, count)) = missing.first_key_value() {
            let name = self
                .catalog
                .decorations
                .get(id)
                .map(|d| d.name.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(id);
            return Err(format!("缺少{name} ×{count}"));
        }
        for (jewel, count) in changed {
            let stock = self.request.patch.stock(self.save);
            if count == 0 {
                stock.remove(&jewel);
            } else {
                stock.insert(jewel, count);
            }
        }
        self.request.patch.edited = items;
        self.request.skipped_decorations = skipped;
        Ok(())
    }

    fn build_snapshot(&mut self) -> Result<()> {
        let edited_looks = match &self.request.patch.armor_edit {
            Some(ArmorEdit::Append(preset) | ArmorEdit::Replace(_, preset)) => Some(&preset.parts),
            _ => self.request.patch.armor_appearances.as_ref(),
        };
        if let Some(looks) = edited_looks {
            // Validate every part, including slots currently left empty.
            for (slot, name) in looks {
                if !slot.is_armor()
                    || self.catalog.equipment.get(name).map(|d| d.slot) != Some(*slot)
                {
                    return Err("防具幻化部位不匹配".into());
                }
            }
        }
        let armor_appearances = self
            .request
            .patch
            .armor_appearances
            .as_ref()
            .unwrap_or(&self.save.armor_appearances);
        self.request.refresh = self.previous.is_none()
            || self.outfit != self.save.outfit
            || armor_appearances != &self.save.armor_appearances
            || self
                .outfit
                .equipped
                .values()
                .any(|id| self.request.patch.edited.contains_key(id));
        self.request.snapshot = if self.request.refresh {
            Some(Arc::new(Snapshot::build(
                self.catalog,
                &self.outfit,
                armor_appearances,
                |id| {
                    self.request
                        .patch
                        .edited
                        .get(&id)
                        .or_else(|| self.save.instances.get(&id))
                },
                self.panels,
            )?))
        } else {
            self.previous.clone()
        };
        Ok(())
    }

    fn validate_style(&self, world: &impl World) -> Result<()> {
        if self.request.refresh
            && let Some(snapshot) = self.request.snapshot()
            && let Some(&model) = snapshot.equipment_models.get(&Slot::Weapon)
            && (model.registered || snapshot.outfit.style > 5)
        {
            let kind = model.native_kind().unwrap_or_default();
            let (_, slots) = world.weapon_style(model, snapshot.outfit.style)?;
            if snapshot.outfit.arts.len() > usize::from(slots)
                || snapshot
                    .outfit
                    .arts
                    .iter()
                    .any(|&a| a != 0 && !world.allows_art(kind, a))
            {
                return Err("风格与狩技不兼容".into());
            }
            if model.registered
                && let Some(&look) = snapshot.models.get(&Slot::Weapon)
                && look != model
            {
                world.weapon_style(look, 0)?;
            }
        }
        Ok(())
    }
}
