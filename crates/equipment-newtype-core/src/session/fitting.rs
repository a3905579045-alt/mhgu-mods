//! Read-only fitting builds temporary snapshots. It never publishes a transaction.
use super::*;

impl Session {
    /// Fit a smithy candidate only for display. Crafting or upgrading a stored
    /// item must not change the loadout that confirm() will actually publish.
    pub fn fitting_snapshot(&mut self, preview: &Preview) -> Result<Snapshot> {
        if !self
            .ticket
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(p, &preview.ticket))
        {
            return Err("expired preview".into());
        }
        let (id, _) = preview.item().ok_or("missing candidate")?;
        let candidate = preview.patch.edited.get(&id).ok_or("missing candidate")?;
        self.fit_item(candidate, None)
    }

    /// Try on the actual armor even when the recipe cannot be paid for.
    /// Keep other layered pieces and leave both the save and trade ticket alone.
    pub fn inspect_armor(&mut self, recipe: &str) -> Result<Snapshot> {
        let save = self.save.as_ref().ok_or("no inventory")?;
        let recipe = self.catalog.recipes.get(recipe).ok_or("missing recipe")?;
        let Product::Craft { equipment } = &recipe.product else {
            return Err("not an armor recipe".into());
        };
        let slot = self
            .catalog
            .equipment
            .get(equipment)
            .ok_or("missing armor")?
            .slot;
        if !slot.is_armor() {
            return Err("not an armor recipe".into());
        }
        let candidate = Instance::new(save.next_id, equipment, slot);
        let mut looks = save.armor_appearances.clone();
        looks.remove(&slot);
        self.fit_item(&candidate, Some(&looks))
    }

    /// Inspect a recipe node without making a purchase request or granting an item.
    /// Used when no matching predecessor exists or the price cannot be paid yet.
    pub fn inspect_node(&mut self, equipment: &str, source: Option<Id>) -> Result<Snapshot> {
        let save = self.save.as_ref().ok_or("no inventory")?;
        let target = self
            .catalog
            .equipment
            .get(equipment)
            .ok_or("missing equipment")?;
        if target.slot.is_armor() {
            return Err("not a tree node".into());
        }
        let mut candidate = if let Some(id) = source {
            let original = save.instances.get(&id).ok_or("missing instance")?;
            if !self.catalog.definition(original)?.same_kind(target) {
                return Err("incompatible derivation".into());
            }
            let mut next = original.clone();
            next.equipment = equipment.into();
            next
        } else {
            Instance::new(save.next_id, equipment, target.slot)
        };
        if !candidate.sockets.is_empty() {
            let panel = self.panels.get(&self.catalog, &candidate)?;
            for (slot, jewel) in candidate.sockets.clone() {
                if !self.catalog.fits(&candidate, &panel, slot, &jewel)? {
                    candidate.sockets.remove(&slot);
                }
            }
        }
        self.fit_item(&candidate, None)
    }

    fn fit_item(
        &mut self,
        candidate: &Instance,
        looks: Option<&ArmorAppearances>,
    ) -> Result<Snapshot> {
        let save = self.save.as_ref().ok_or("no inventory")?;
        let mut outfit = save.outfit.clone();
        let def = self.catalog.definition(candidate)?;
        outfit.equipped.insert(def.slot, candidate.id);
        if def.slot == Slot::Weapon
            && def
                .model
                .is_some_and(|m| reset_style(self.snapshot(), m, outfit.style))
        {
            outfit.style = 0;
        }
        Snapshot::build(
            &self.catalog,
            &outfit,
            looks.unwrap_or(&save.armor_appearances),
            |key| {
                if key == candidate.id {
                    Some(candidate)
                } else {
                    save.instances.get(&key)
                }
            },
            &mut self.panels,
        )
    }
}
