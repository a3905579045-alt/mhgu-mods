//! Resolve equipment changes on a draft outfit. Smithy fittings only build a snapshot.
use super::*;
use crate::{character::Outfit, content::Equipment};

impl Outfit {
    pub(super) fn equip(
        &mut self,
        id: Id,
        def: &Equipment,
        previous: Option<&Snapshot>,
        world: &impl World,
    ) -> Result<()> {
        if def.slot == Slot::Weapon
            && let Some(model) = def.model
        {
            let same_kind = previous
                .and_then(|s| s.equipment_models.get(&Slot::Weapon))
                .is_some_and(|m| m.registered == model.registered && m.kind == model.kind);
            // Only GU styles are shared across native weapon types.
            if !same_kind && (model.registered || self.style > 5) {
                self.style = 0;
                // The default style allows one SP art.
                self.sp &= self.sp.wrapping_neg();
            }
            let (style, slots) = world.weapon_style(model, self.style)?;
            self.style = style;
            let slots = slots.min(3);
            self.arts.truncate(usize::from(slots));
            self.sp &= (1 << slots) - 1;
            let kind = model.native_kind().unwrap_or_default();
            for (i, art) in self.arts.iter_mut().enumerate() {
                if *art != 0 && !world.allows_art(kind, *art) {
                    *art = 0;
                    self.sp &= !(1 << i);
                }
            }
        }
        self.equipped.insert(def.slot, id);
        Ok(())
    }
}

impl Session {
    /// Fit a smithy candidate only for display. Crafting or upgrading a stored
    /// item must not change the loadout that confirm() will actually publish.
    pub fn fitting_snapshot(&mut self, preview: &Preview, world: &impl World) -> Result<Snapshot> {
        if !self
            .ticket
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(p, &preview.ticket))
        {
            return Err("预览已过期".into());
        }
        let (id, _) = preview.item().ok_or("missing candidate")?;
        let candidate = preview.patch.edited.get(&id).ok_or("missing candidate")?;
        self.fit_item(candidate, None, world)
    }

    /// Try on the actual armor even when the recipe cannot be paid for.
    /// Keep other layered pieces and leave both the save and trade ticket alone.
    pub fn inspect_armor(&mut self, recipe: &str, world: &impl World) -> Result<Snapshot> {
        self.inspect_armor_set(&[recipe], world)
    }

    /// Try on one or more armor pieces at once (e.g. a full armor set in the Smithy)
    /// without creating a trade ticket or modifying the save.
    pub fn inspect_armor_set(&mut self, recipes: &[&str], world: &impl World) -> Result<Snapshot> {
        let save = self.save.as_ref().ok_or("no inventory")?;
        if recipes.is_empty() {
            return Err("not an armor recipe".into());
        }
        let mut outfit = save.outfit.clone();
        let mut looks = save.armor_appearances.clone();
        let mut candidates = BTreeMap::new();
        for (offset, &key) in recipes.iter().enumerate() {
            let recipe = self.catalog.recipes.get(key).ok_or("missing recipe")?;
            let Product::Craft { equipment } = &recipe.product else {
                return Err("not an armor recipe".into());
            };
            let def = self
                .catalog
                .equipment
                .get(equipment)
                .ok_or("missing armor")?;
            if !def.slot.is_armor() {
                return Err("not an armor recipe".into());
            }
            let id = save.next_id + offset as u64;
            let candidate = Instance::new(id, equipment, def.slot);
            looks.remove(&def.slot);
            outfit.equip(id, def, self.snapshot(), world)?;
            candidates.insert(id, candidate);
        }
        Snapshot::build(
            &self.catalog,
            &outfit,
            &looks,
            |key| candidates.get(&key).or_else(|| save.instances.get(&key)),
            &mut self.panels,
        )
    }

    /// Inspect a recipe node without making a purchase request or granting an item.
    /// Used when no matching predecessor exists or the price cannot be paid yet.
    pub fn inspect_node(
        &mut self,
        equipment: &str,
        source: Option<Id>,
        world: &impl World,
    ) -> Result<Snapshot> {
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
            let original = save.instances.get(&id).ok_or("找不到这件装备")?;
            if !self.catalog.definition(original)?.same_kind(target) {
                return Err("incompatible derivation".into());
            }
            derive_item(&self.catalog, &mut self.panels, original, equipment)?
        } else {
            Instance::new(save.next_id, equipment, target.slot)
        };
        if !candidate.sockets.is_empty() {
            let panel = self.panels.get(&self.catalog, &candidate)?;
            self.catalog.detach_unfit(&mut candidate, &panel)?;
        }
        self.fit_item(&candidate, None, world)
    }

    fn fit_item(
        &mut self,
        candidate: &Instance,
        looks: Option<&ArmorAppearances>,
        world: &impl World,
    ) -> Result<Snapshot> {
        let save = self.save.as_ref().ok_or("no inventory")?;
        let mut outfit = save.outfit.clone();
        let def = self.catalog.definition(candidate)?;
        outfit.equip(candidate.id, def, self.snapshot(), world)?;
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
