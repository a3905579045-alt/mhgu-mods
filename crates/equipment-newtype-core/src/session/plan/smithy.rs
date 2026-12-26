//! Recipe validation and per-instance changes. Incompatible jewels are refunded
//! in the same patch as the equipment change, never while browsing a recipe.
use super::*;

impl Draft<'_> {
    pub(super) fn forge(
        &mut self,
        recipe: &str,
        target: Option<Id>,
        world: &impl World,
    ) -> Result<()> {
        let recipe = self.catalog.recipes.get(recipe).ok_or("missing recipe")?;
        self.request.rank = recipe.rank;
        self.request.cost = recipe.cost.clone();
        if self.request.rank != 0 && world.rank() < self.request.rank {
            return Err("recipe locked".into());
        }
        world.check(&self.request.cost)?;
        let mut previous_panel = None;
        let next = match (&recipe.product, target) {
            (Product::Craft { equipment }, None) => {
                if self.save.instances.len() >= CAPACITY || self.save.next_id == Id::MAX {
                    return Err("box full".into());
                }
                let slot = self
                    .catalog
                    .equipment
                    .get(equipment)
                    .ok_or("missing equipment")?
                    .slot;
                Some(Instance::new(self.save.next_id, equipment, slot))
            }
            (Product::Decorate { jewel }, None) => {
                grant(self.request.patch.stock(self.save), jewel)?;
                None
            }
            (Product::Derive { from, into }, Some(id)) => {
                let mut next = self.item(id)?.clone();
                if next.equipment != *from {
                    return Err("wrong derivation source".into());
                }
                next.equipment.clone_from(into);
                Some(next)
            }
            (Product::UpgradeArmor { equipment, level }, Some(id)) => {
                let mut next = self.item(id)?.clone();
                if next.equipment != *equipment || next.armor_level != Some(*level) {
                    return Err("wrong armor upgrade target".into());
                }
                next.armor_level = Some(level.checked_add(1).ok_or("invalid armor level")?);
                Some(next)
            }
            (
                Product::Augment {
                    equipment,
                    modifiers,
                    group,
                },
                Some(id),
            ) => {
                let mut next = self.item(id)?.clone();
                if !equipment.matches(&next.equipment, self.catalog.definition(&next)?, modifiers) {
                    return Err("wrong augment target".into());
                }
                let old = match group {
                    Some(key) => next.tuning.get(key).map(Vec::as_slice).unwrap_or_default(),
                    None => next.augment.as_slice(),
                };
                if old == modifiers {
                    return Err("已应用该客制".into());
                }
                if !modifiers.is_empty() {
                    previous_panel = Some(self.panels.get(self.catalog, &next)?);
                }
                if let Some(key) = group {
                    if modifiers.is_empty() {
                        next.tuning.remove(key);
                    } else {
                        next.tuning.insert(key.clone(), modifiers.clone());
                    }
                } else {
                    next.augment = modifiers.clone();
                }
                Some(next)
            }
            _ => return Err("wrong recipe target".into()),
        };

        if let Some(edited) = next {
            self.stage_item(edited, previous_panel.as_ref(), world)?;
        }
        Ok(())
    }

    fn stage_item(
        &mut self,
        mut edited: Instance,
        previous_panel: Option<&Arc<Panel>>,
        world: &impl World,
    ) -> Result<()> {
        if let Some(model) = self
            .catalog
            .definition(&edited)?
            .model
            .filter(|m| m.registered)
        {
            world.weapon_slots(model, 0)?;
        }
        let panel = self.panels.get(self.catalog, &edited)?;
        if previous_panel == Some(&panel) {
            return Err("已应用该客制".into());
        }
        for (&socket, jewel) in &edited.sockets {
            if !self.catalog.fits(&edited, &panel, socket, jewel)? {
                self.request
                    .returned
                    .push((edited.id, socket, jewel.clone()));
                grant(self.request.patch.stock(self.save), jewel)?;
            }
        }
        for (_, key, _) in &self.request.returned {
            edited.sockets.remove(key);
        }
        self.request.candidate = Some((edited.id, panel));
        self.request.patch.edited.insert(edited.id, edited);

        Ok(())
    }
}
