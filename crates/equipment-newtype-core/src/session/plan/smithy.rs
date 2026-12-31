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
        if self.request.rank != 0 && world.rank() < self.request.rank {
            return Err("尚未解锁配方".into());
        }
        let cost = world.forge_cost(recipe);
        if cost != &Cost::default() {
            world.check(cost)?;
            self.request.cost = cost.clone();
        }
        let mut previous_panel = None;
        let next = match (&recipe.product, target) {
            (Product::Craft { equipment }, None) => {
                if !self.save.has_equipment_space() {
                    return Err("装备箱已满".into());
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
                let source = self.item(id)?;
                if source.equipment != *from {
                    return Err("wrong derivation source".into());
                }
                let next = derive_item(self.catalog, self.panels, source, into)?;
                self.request.removed_groups = source.modifiers.len() - next.modifiers.len();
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
                if modifiers.is_empty() {
                    next.modifiers.remove(group).ok_or("未应用该客制")?;
                } else {
                    if next.modifiers.get(group) == Some(modifiers) {
                        return Err("已应用该客制".into());
                    }
                    previous_panel = Some(self.panels.get(self.catalog, &next)?);
                    next.modifiers.insert(group.clone(), modifiers.clone());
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

    pub(super) fn stage_item(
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
            world.weapon_style(model, 0)?;
        }
        let panel = self.panels.get(self.catalog, &edited)?;
        if previous_panel == Some(&panel) {
            return Err("已应用该客制".into());
        }
        self.request.returned = self.catalog.detach_unfit(&mut edited, &panel)?;
        for (_, _, jewel) in &self.request.returned {
            grant(self.request.patch.stock(self.save), jewel)?;
        }
        self.request.candidate = Some((edited.id, panel));
        self.request.patch.edited.insert(edited.id, edited);

        Ok(())
    }
}
