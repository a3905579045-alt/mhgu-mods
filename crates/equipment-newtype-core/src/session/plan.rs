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
            .ok_or_else(|| format!("missing instance {id}"))
    }

    pub(super) fn prepare(mut self, command: Command, world: &impl World) -> Result<()> {
        match command {
            Command::Switch(_) => {}
            Command::Equip(id) => self.equip(id, world)?,
            Command::Forge { recipe, target } => self.forge(&recipe, target, world)?,
            Command::Socket {
                item,
                socket,
                jewel,
            } => self.socket(item, socket, jewel)?,
            Command::Apply(index) => self.apply_preset(index)?,
            Command::Remember(name) => self.remember(name)?,
            Command::SaveArmorPreset { index, preset } => self.save_armor_preset(index, preset)?,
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
                let proceeds = sale_value(self.catalog, &jewel, quantity, available)?;
                world.check_credit(proceeds)?;
                self.request.sale = Some(Sale {
                    jewel,
                    quantity,
                    proceeds,
                });
            }
        }
        self.build_snapshot()?;
        self.validate_style(world)
    }

    fn equip(&mut self, id: Id, world: &impl World) -> Result<()> {
        let selected = self.item(id)?;
        let def = self.catalog.definition(selected)?;
        if def.slot == Slot::Weapon
            && let Some(model) = def.model
        {
            if reset_style(self.previous.as_deref(), model, self.outfit.style) {
                self.outfit.style = 0;
                // Both cases use Guild's SP allowance.
                if self.outfit.sp != 0 {
                    self.outfit.sp &= self.outfit.sp.wrapping_neg();
                }
            }
            let slots = world
                .weapon_slots(model, selected.level, self.outfit.style)?
                .min(3);
            self.outfit.arts.truncate(usize::from(slots));
            self.outfit.sp &= (1 << slots) - 1;
            let art_kind = if model.registered { 0 } else { model.kind };
            for (i, art) in self.outfit.arts.iter_mut().enumerate() {
                if *art != 0 && !world.allows_art(art_kind, *art) {
                    *art = 0;
                    self.outfit.sp &= !(1 << i);
                }
            }
        }
        self.outfit.equipped.insert(def.slot, id);
        Ok(())
    }

    fn socket(&mut self, id: Id, socket: u16, jewel: Option<String>) -> Result<()> {
        let mut edited = self.item(id)?.clone();
        let panel = self.panels.get(self.catalog, &edited)?;
        if panel.socket(socket).is_none() {
            return Err("missing socket".into());
        }
        let stock = self.request.patch.stock(self.save);
        if let Some(old) = edited.sockets.remove(&socket) {
            grant(stock, &old)?;
        }
        if let Some(new) = jewel {
            if !self.catalog.fits(&edited, &panel, socket, &new)? {
                return Err("incompatible decoration".into());
            }
            take(stock, &new)?;
            edited.sockets.insert(socket, new);
        }
        self.request.patch.edited.insert(id, edited);
        Ok(())
    }

    fn remember(&mut self, name: String) -> Result<()> {
        if name.trim().is_empty() {
            return Err("empty preset name".into());
        }
        let mut sockets = BTreeMap::new();
        for &id in self.outfit.equipped.values() {
            sockets.insert(id, self.item(id)?.sockets.clone());
        }
        self.request.patch.remember = Some(Preset {
            name,
            outfit: self.outfit.clone(),
            sockets,
        });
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
        let (changed, missing) = preset_balances(self.save, preset)?;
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
        self.request.patch.edited = preset_items(self.save, preset)?;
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
            let kind = if model.registered { 0 } else { model.kind };
            let slots = world.weapon_slots(model, snapshot.weapon_level, snapshot.outfit.style)?;
            if (model.registered && snapshot.outfit.style != 0)
                || snapshot.outfit.arts.len() > usize::from(slots)
                || snapshot
                    .outfit
                    .arts
                    .iter()
                    .any(|&a| a != 0 && !world.allows_art(kind, a))
            {
                return Err(if model.registered {
                    "扩展武器限专用风格及通用狩技"
                } else {
                    "风格与狩技不兼容"
                }
                .into());
            }
            if model.registered
                && let Some(&look) = snapshot.models.get(&Slot::Weapon)
                && look != model
            {
                world.weapon_slots(look, 1, 0)?;
            }
        }
        Ok(())
    }
}
