//! Game-thread session. The live Classic box, styles and decorations remain owned by GU.
use crate::{
    Result,
    character::{
        ArmorAppearances, ArmorPreset, Counts, Id, Instance, Preset, Save, Slot, System, grant,
        take,
    },
    content::{Catalog, Cost, Panel, Product, Recipe},
    loadout::{Panels, Snapshot},
};
use alloc::{collections::BTreeMap, format, string::String, sync::Arc, vec::Vec};

mod fitting;
mod plan;
mod presets;
use presets::{preset_balances, preset_items};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Village,
    OfflineHub,
    OnlineHub,
    Preparing,
    Quest,
    Fixed,
}
impl Place {
    pub fn may_edit(self) -> bool {
        matches!(self, Self::Village | Self::OfflineHub | Self::OnlineHub)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Switch(System),
    Equip(Id),
    /// Clear only the slot occupied by this armor piece or charm.
    Unequip(Id),
    Socket {
        item: Id,
        socket: u16,
        jewel: Option<String>,
    },
    /// Remove all decorations from one item (`Some`) or every equipped item (`None`).
    ClearSockets(Option<Id>),
    SellDecoration {
        jewel: String,
        quantity: u32,
    },
    /// Sell an unequipped equipment instance, returning mounted decorations to stock.
    SellEquipment(Id),
    Forge {
        recipe: String,
        target: Option<Id>,
    },
    Appearance {
        slot: Slot,
        definition: Option<String>,
    },
    /// Replace all five overrides together. Omitted parts show their own model.
    ArmorAppearances(ArmorAppearances),
    /// Append or replace a named draft, without applying it to the hunter.
    SaveArmorPreset {
        index: Option<usize>,
        preset: ArmorPreset,
    },
    DeleteArmorPreset(usize),
    SetString {
        item: Id,
        group: String,
        stat: crate::stat::Stat,
        value: Option<String>,
    },
    WeaponAppearance {
        item: Id,
        definition: Option<String>,
    },
    Style {
        style: u16,
        arts: Vec<u16>,
        sp: u8,
    },
    Remember(String),
    OverwritePreset {
        index: usize,
        name: Option<String>,
    },
    RenamePreset {
        index: usize,
        name: String,
    },
    DeletePreset(usize),
    Apply(usize),
}

/// The owner of GU resources must check current totals and debit or credit atomically.
/// A failed activation may already have detached the old bindings, so rollback is explicit.
pub trait World {
    /// Initialize a directly crafted item once payment succeeds. This cannot fail.
    /// Keep its identity and sockets intact. Previews, starter grants and upgrades skip this hook.
    fn on_craft(&mut self, _catalog: &Catalog, _item: &mut Instance) {}
    fn rank(&self) -> u16;
    fn allows_art(&self, kind: u16, art: u16) -> bool;
    /// Resolve the weapon's default (0) or a selected style to its ID and Hunter Art capacity.
    fn weapon_style(&self, _model: crate::content::Model, style: u16) -> Result<(u16, u8)> {
        Ok((style, 3))
    }
    /// Quote the same price for browsing and confirmation without changing the catalog.
    fn forge_cost<'a>(&self, recipe: &'a Recipe) -> &'a Cost {
        &recipe.cost
    }
    fn check(&self, cost: &Cost) -> Result<()>;
    fn activate(&mut self, next: Option<&Snapshot>) -> Result<()>;
    fn restore(&mut self, previous: Option<&Snapshot>);
    fn debit(&mut self, cost: &Cost) -> Result<()>;
    /// Remaining wallet space for equipment and decoration sales.
    fn sale_capacity(&self) -> Result<u32> {
        Ok(u32::MAX)
    }
    /// Check that the full amount fits in the current hunter's GU wallet, without writing.
    fn check_credit(&self, _money: u32) -> Result<()> {
        Err("无法出售装饰品".into())
    }
    /// Recheck the balance and credit the entire amount atomically. Never clamp or write on Err.
    fn credit(&mut self, _money: u32) -> Result<()> {
        Err("无法出售装饰品".into())
    }
}

#[derive(Default)]
struct Patch {
    initial: Option<Save>,
    edited: BTreeMap<Id, Instance>,
    armor_appearances: Option<ArmorAppearances>,
    stock: Option<Counts>,
    loadout_edit: Option<LoadoutEdit>,
    armor_edit: Option<ArmorEdit>,
}

enum LoadoutEdit {
    Append(Preset),
    Replace(usize, Preset),
    Rename(usize, String),
    Delete(usize),
}

enum ArmorEdit {
    Append(ArmorPreset),
    Replace(usize, ArmorPreset),
    Delete(usize),
}
impl Patch {
    fn stock(&mut self, save: &Save) -> &mut Counts {
        self.stock.get_or_insert_with(|| save.decorations.clone())
    }
    fn weapon_appearance(
        &mut self,
        catalog: &Catalog,
        item: &Instance,
        definition: Option<String>,
    ) -> Result<()> {
        // A stored weapon isn't necessarily part of the candidate snapshot.
        let weapon = catalog.definition(item)?;
        if weapon.slot != Slot::Weapon
            || definition.as_ref().is_some_and(|name| {
                !catalog
                    .equipment
                    .get(name)
                    .is_some_and(|look| weapon.can_wear_appearance(look))
            })
        {
            return Err("武器外观不匹配".into());
        }
        let mut edited = item.clone();
        edited.weapon_appearance = definition;
        self.edited.insert(item.id, edited);
        Ok(())
    }
    fn publish(&self, save: &mut Save, catalog: &Catalog, world: &mut impl World) {
        for (&id, item) in &self.edited {
            let mut item = item.clone();
            // All existing IDs are strictly below next_id. Only Craft allocates it.
            if id == save.next_id {
                world.on_craft(catalog, &mut item);
                save.next_id += 1;
            }
            save.instances.insert(id, item);
        }
        if let Some(looks) = &self.armor_appearances {
            save.armor_appearances.clone_from(looks);
        }
        // Preview validated the indices. The ticket expires on any other edit.
        match &self.armor_edit {
            Some(ArmorEdit::Append(preset)) => save.armor_presets.push(preset.clone()),
            Some(ArmorEdit::Replace(i, preset)) => save.armor_presets[*i] = preset.clone(),
            Some(ArmorEdit::Delete(i)) => {
                save.armor_presets.remove(*i);
            }
            None => {}
        }
        if let Some(stock) = &self.stock {
            save.decorations = stock.clone();
        }
        // Names are display text. Registering a new row must not overwrite a namesake.
        match &self.loadout_edit {
            Some(LoadoutEdit::Append(preset)) => save.loadouts.push(preset.clone()),
            Some(LoadoutEdit::Replace(i, preset)) => save.loadouts[*i] = preset.clone(),
            Some(LoadoutEdit::Rename(i, name)) => save.loadouts[*i].name.clone_from(name),
            Some(LoadoutEdit::Delete(i)) => {
                save.loadouts.remove(*i);
            }
            None => {}
        }
    }
}

enum Sale {
    Decoration {
        jewel: String,
        quantity: u32,
        proceeds: u32,
    },
    Equipment {
        item: Id,
        proceeds: u32,
        affected_loadouts: usize,
    },
}

impl Sale {
    fn proceeds(&self) -> u32 {
        match self {
            Self::Decoration { proceeds, .. } | Self::Equipment { proceeds, .. } => *proceeds,
        }
    }
}

fn sale_proceeds(price: u32, world: &impl World) -> Result<u32> {
    if price == 0 {
        return Err("此装备不可出售".into());
    }
    let amount = price.min(world.sale_capacity()?);
    if amount > 0 {
        world.check_credit(amount)?;
    }
    Ok(amount)
}

fn sale_value(catalog: &Catalog, jewel: &str, quantity: u32, available: u32) -> Result<u32> {
    let price = catalog
        .decorations
        .get(jewel)
        .map(|d| d.sell_price)
        .filter(|&price| price != 0)
        .ok_or("此装饰品不可出售")?;
    if quantity == 0 || quantity > available {
        return Err("可出售数量不足".into());
    }
    price
        .checked_mul(quantity)
        .ok_or_else(|| "出售金额超出范围".into())
}

pub struct Preview {
    ticket: Arc<()>,
    patch: Patch,
    system: System,
    snapshot: Option<Arc<Snapshot>>,
    candidate: Option<(Id, Arc<Panel>)>,
    returned: Vec<(Id, u16, String)>,
    skipped_decorations: usize,
    removed_groups: usize,
    rank: u16,
    cost: Cost,
    sale: Option<Sale>,
    refresh: bool,
}
impl Preview {
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_deref()
    }
    pub fn item(&self) -> Option<(Id, &Panel)> {
        self.candidate.as_ref().map(|(id, p)| (*id, p.as_ref()))
    }
    /// Changed or newly crafted instance, including its candidate sockets and weapon finish.
    pub fn edited(&self, id: Id) -> Option<&Instance> {
        self.patch.edited.get(&id)
    }
    pub fn returned(&self) -> &[(Id, u16, String)] {
        &self.returned
    }
    /// Requests in a saved preset that no longer fit. They do not own jewels.
    pub fn skipped_decorations(&self) -> usize {
        self.skipped_decorations
    }
    /// Number of incompatible groups automatically cleared by this derivation.
    pub fn removed_groups(&self) -> usize {
        self.removed_groups
    }
    pub fn cost(&self) -> &Cost {
        &self.cost
    }
    /// Total GU zenny to receive on confirmation. Zero for non-sale commands.
    pub fn proceeds(&self) -> u32 {
        self.sale.as_ref().map_or(0, Sale::proceeds)
    }
    /// Number of saved equipment loadouts referencing an item about to be sold.
    pub fn affected_loadouts(&self) -> usize {
        match self.sale {
            Some(Sale::Equipment {
                affected_loadouts, ..
            }) => affected_loadouts,
            _ => 0,
        }
    }
    pub fn system(&self) -> System {
        self.system
    }
    pub fn is_first_switch(&self) -> bool {
        self.patch.initial.is_some()
    }
}

pub struct Session {
    character: u64,
    catalog: Arc<Catalog>,
    save: Option<Save>,
    snapshot: Option<Arc<Snapshot>>,
    unavailable: Option<String>,
    panels: Panels,
    place: Place,
    ticket: Option<Arc<()>>,
    revision: u64,
    dirty: bool,
}

/// Fitting and forging both validate the carried operations against the target.
/// Buying a recipe and keeping an existing customization are separate decisions.
fn derive_item(
    catalog: &Catalog,
    panels: &mut Panels,
    source: &Instance,
    target: &str,
) -> Result<Instance> {
    let mut next = source.clone();
    next.equipment = target.into();
    if next.modifiers.is_empty() || panels.get(catalog, &next).is_ok() {
        return Ok(next);
    }

    // Keep a valid combination intact on the fast path. On failure, check
    // the base first, then restore whole groups in stable order.
    let mut groups = core::mem::take(&mut next.modifiers);
    if let Some((key, affixes)) = groups.remove_entry(crate::character::AFFIXES) {
        next.modifiers.insert(key, affixes);
    }
    panels.get(catalog, &next)?;
    for (key, modifiers) in groups {
        next.modifiers.insert(key.clone(), modifiers);
        if panels.get(catalog, &next).is_err() {
            next.modifiers.remove(&key);
        }
    }
    Ok(next)
}

/// Balance updates can change sockets without a versioned ID migration.
/// Leave unresolved equipment and jewels for normal missing-content handling.
fn detach_stale_jewels(
    catalog: &Catalog,
    panels: &mut Panels,
    item: &mut Instance,
) -> Vec<(Id, u16, String)> {
    if item.sockets.is_empty() {
        return Vec::new();
    }
    panels
        .get(catalog, item)
        .and_then(|panel| catalog.detach_unfit(item, &panel))
        .unwrap_or_default()
}

impl Session {
    pub fn open(catalog: Arc<Catalog>, character: u64, mut save: Option<Save>) -> Result<Self> {
        if character == 0 {
            return Err("missing character identity".into());
        }
        let mut panels = Panels::default();
        let mut unavailable = None;
        let mut snapshot = None;
        let mut dirty = false;
        if let Some(s) = &mut save {
            s.validate(character)?;
            if let Some(migrated) = catalog.migrate(s)? {
                *s = migrated;
                dirty = true;
            }
            // The last Newtype outfit must also be usable when starting in Classic.
            // Only real mounts belong to the inventory, even across shared presets.
            for item in s.instances.values_mut() {
                for (_, _, jewel) in detach_stale_jewels(&catalog, &mut panels, item) {
                    grant(&mut s.decorations, &jewel)?;
                    dirty = true;
                }
            }
            if s.preferred_system == System::Newtype {
                match Snapshot::build(
                    &catalog,
                    &s.outfit,
                    &s.armor_appearances,
                    |id| s.instances.get(&id),
                    &mut panels,
                ) {
                    Ok(active) => snapshot = Some(Arc::new(active)),
                    Err(e) => unavailable = Some(e),
                }
            }
        }
        Ok(Self {
            character,
            catalog,
            save,
            snapshot,
            unavailable,
            panels,
            place: Place::Preparing,
            ticket: None,
            revision: 1,
            dirty,
        })
    }

    pub fn active(&self) -> System {
        if self.snapshot().is_some() {
            System::Newtype
        } else {
            System::Classic
        }
    }
    pub fn unavailable(&self) -> Option<&str> {
        self.unavailable.as_deref()
    }
    /// Temporary GU binding failure. Preserve both the file and the player's preference.
    pub fn fallback(&mut self, reason: String) {
        self.cancel();
        self.snapshot = None;
        self.unavailable = Some(reason);
        self.revision += 1;
    }
    pub fn place(&self) -> Place {
        self.place
    }
    pub fn set_place(&mut self, place: Place) {
        if self.place != place {
            self.cancel();
            self.place = place;
            self.revision += 1;
        }
    }
    pub fn snapshot(&self) -> Option<&Snapshot> {
        if self.place == Place::Fixed {
            None
        } else {
            self.snapshot.as_deref()
        }
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
    pub fn saved(&self) -> Option<&Save> {
        self.save.as_ref()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn computed_panels(&self) -> usize {
        self.panels.computed
    }
    pub fn clear_panels(&mut self) {
        self.panels.clear();
    }
    pub fn panel(&mut self, id: Id) -> Result<Arc<Panel>> {
        if self.active() != System::Newtype {
            return Err("inactive equipment".into());
        }
        let item = self
            .save
            .as_ref()
            .and_then(|s| s.instances.get(&id))
            .ok_or("找不到这件装备")?;
        self.panels.get(&self.catalog, item)
    }
    pub fn cancel(&mut self) {
        self.ticket = None;
    }

    pub fn preview(&mut self, command: Command, world: &impl World) -> Result<Preview> {
        self.cancel();
        if !self.place.may_edit() {
            return Err("cannot change equipment here".into());
        }
        let catalog = &self.catalog;
        let mut request = Preview {
            ticket: Arc::new(()),
            patch: Patch::default(),
            system: System::Newtype,
            snapshot: None,
            candidate: None,
            returned: Vec::new(),
            skipped_decorations: 0,
            removed_groups: 0,
            cost: Cost::default(),
            sale: None,
            rank: 0,
            refresh: true,
        };
        let mut initial = None;
        let mut current = self.save.as_ref();
        if let Command::Switch(system) = command {
            if self.active() == system {
                return Err("already active".into());
            }
            request.system = system;
            if system == System::Classic {
                self.ticket = Some(Arc::clone(&request.ticket));
                return Ok(request);
            }
            if current.is_none() {
                initial = Some(Save::initial(self.character, catalog)?);
                current = initial.as_ref();
            }
        } else if self.active() != System::Newtype {
            return Err("inactive equipment".into());
        }
        let save = current.ok_or("no inventory")?;

        plan::Draft::new(
            save,
            catalog,
            &mut self.panels,
            &self.snapshot,
            &mut request,
        )
        .prepare(command, world)?;
        request.patch.initial = initial;
        self.ticket = Some(Arc::clone(&request.ticket));
        Ok(request)
    }

    pub fn confirm(&mut self, request: &Preview, world: &mut impl World) -> Result<()> {
        // Identity is session-local even when two characters have the same revision and item IDs.
        if !self.place.may_edit()
            || !self
                .ticket
                .as_ref()
                .is_some_and(|t| Arc::ptr_eq(t, &request.ticket))
        {
            return Err("预览已过期".into());
        }
        self.cancel();
        if let Some(sale) = &request.sale {
            match sale {
                Sale::Decoration {
                    jewel,
                    quantity,
                    proceeds,
                } => {
                    let stock = &mut self.save.as_mut().ok_or("no inventory")?.decorations;
                    let available = stock.get_mut(jewel).ok_or("可出售数量不足")?;
                    let price = sale_value(&self.catalog, jewel, *quantity, *available)?;
                    let total = sale_proceeds(price, world)?;
                    if total != *proceeds {
                        return Err("售价已变更".into());
                    }
                    let remaining = *available - *quantity;
                    if total > 0 {
                        world.credit(total)?;
                    }
                    // No model changes, map allocations or fallible validation after the GU write.
                    if remaining == 0 {
                        stock.remove(jewel);
                    } else {
                        *available = remaining;
                    }
                }
                Sale::Equipment { item, proceeds, .. } => {
                    let save = self.save.as_ref().ok_or("no inventory")?;
                    if save.outfit.equipped.values().any(|&id| id == *item) {
                        return Err("无法出售正在穿戴的装备".into());
                    }
                    let instance = save.instances.get(item).ok_or("找不到这件装备")?;
                    let price = self.catalog.equipment_sell_price(&instance.equipment);
                    let total = sale_proceeds(price, world)?;
                    if total != *proceeds {
                        return Err("售价已变更".into());
                    }
                    let mut next_stock = save.decorations.clone();
                    for jewel in instance.sockets.values() {
                        grant(&mut next_stock, jewel)?;
                    }
                    if total > 0 {
                        world.credit(total)?;
                    }
                    let save = self.save.as_mut().expect("validated inventory");
                    save.instances.remove(item);
                    save.decorations = next_stock;
                    save.loadouts.retain_mut(|preset| {
                        let Some(slot) = preset
                            .outfit
                            .equipped
                            .iter()
                            .find_map(|(&slot, &id)| (id == *item).then_some(slot))
                        else {
                            return true;
                        };
                        if slot == Slot::Weapon {
                            return false;
                        }
                        preset.outfit.equipped.remove(&slot);
                        preset.sockets.remove(item);
                        true
                    });
                    self.panels.clear();
                }
            }
            self.revision += 1;
            self.dirty = true;
            return Ok(());
        }
        if request.rank != 0 && world.rank() < request.rank {
            return Err("尚未解锁配方".into());
        }
        if request.cost != Cost::default() {
            world.check(&request.cost)?;
        }
        if request.refresh
            && let Err(reason) = world.activate(request.snapshot())
        {
            world.restore(self.snapshot());
            return Err(reason);
        }
        if request.cost != Cost::default()
            && let Err(reason) = world.debit(&request.cost)
        {
            if request.refresh {
                world.restore(self.snapshot());
            }
            return Err(reason);
        }
        if let Some(initial) = &request.patch.initial {
            self.save = Some(initial.clone());
        }
        let save = self.save.as_mut().expect("validated inventory");
        request.patch.publish(save, &self.catalog, world);
        save.preferred_system = request.system;
        if let Some(active) = request.snapshot() {
            save.outfit = active.outfit.clone();
        }
        self.snapshot = request.snapshot.clone();
        self.unavailable = None;
        self.revision += 1;
        self.dirty = true;
        Ok(())
    }

    /// Queue a missing or obsolete preview on the ordinary GU save path.
    /// Only the owner of the fully decoded character calls this on load.
    pub fn refresh_preview(&mut self, file: &[u8]) {
        if !self.dirty
            && let Some(save) = &self.save
        {
            self.dirty = crate::save::preview::needs_update(file, save);
        }
    }

    pub fn pending_save(&self) -> Result<Option<Save>> {
        if !self.dirty {
            return Ok(None);
        }
        let mut next = self.save.clone().ok_or("no inventory")?;
        next.generation = next
            .generation
            .checked_add(1)
            .ok_or("generation exhausted")?;
        Ok(Some(next))
    }
    pub fn saved_successfully(&mut self, written: &Save) -> Result<()> {
        let save = self.save.as_mut().ok_or("no inventory")?;
        if written.character_id != self.character
            || save.generation.checked_add(1) != Some(written.generation)
        {
            return Err("different save batch".into());
        }
        save.generation = written.generation;
        self.dirty = save != written;
        Ok(())
    }
}
