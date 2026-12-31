//! Translate a resolved personal loadout to GU units at the SDK boundary.
use equipment_newtype_core::{
    Result,
    character::Slot,
    content::{Catalog, Cost, Model, Recipe},
    loadout::Snapshot,
    session::{Session, World},
    stat::{Ailment, Element, Stat, Stats},
    weapon::offhand::Attribute,
};
use mhgu_sdk::{
    equipment_session as host,
    weapon::{
        Element as GuElement,
        trade::{MAX_ZENNY, Material, Recipe as GuRecipe},
    },
};

pub const SLOTS: [Slot; 7] = [
    Slot::Weapon,
    Slot::Head,
    Slot::Chest,
    Slot::Arms,
    Slot::Waist,
    Slot::Legs,
    Slot::Charm,
];

// DBF78 indexes the armour table. Weapon element IDs have dragon before ice.
pub const RESISTS: [Element; 5] = [
    Element::Fire,
    Element::Water,
    Element::Thunder,
    Element::Ice,
    Element::Dragon,
];

// GU uses the same IDs for both hands and stores elements and ailments in one slot.
pub(crate) static ATTRIBUTES: [(GuElement, Stat); 9] = [
    (GuElement::FIRE, Stat::Element(Element::Fire)),
    (GuElement::WATER, Stat::Element(Element::Water)),
    (GuElement::THUNDER, Stat::Element(Element::Thunder)),
    (GuElement::ICE, Stat::Element(Element::Ice)),
    (GuElement::DRAGON, Stat::Element(Element::Dragon)),
    (GuElement::POISON, Stat::Ailment(Ailment::Poison)),
    (GuElement::PARALYSIS, Stat::Ailment(Ailment::Paralysis)),
    (GuElement::SLEEP, Stat::Ailment(Ailment::Sleep)),
    (GuElement::BLAST, Stat::Ailment(Ailment::Blast)),
];

pub fn status_element(values: &host::StatusValues, index: usize) -> Option<Attribute> {
    ATTRIBUTES
        .iter()
        .find(|(id, _)| i16::from(id.id()) == values.elements[index])
        .map(|(_, stat)| Attribute {
            stat: stat.clone(),
            amount: values.amounts[index],
        })
}

/// GU's settled values already include food, inventory, skills and quest effects.
/// Keep these in the view only. A candidate uses its own equipment calculation.
pub fn status_stats(values: host::StatusValues) -> Stats {
    let mut stats = Stats::from([
        (Stat::Attack, i32::from(values.attack)),
        (Stat::Defense, i32::from(values.defense)),
        (Stat::Affinity, i32::from(values.affinity)),
    ]);
    for (e, n) in RESISTS.into_iter().zip(values.resistances) {
        stats.insert(Stat::Resistance(e), i32::from(n));
    }
    if let Some(attr) = status_element(&values, 0) {
        stats.insert(attr.stat, i32::from(attr.amount));
    }
    stats
}

// Bind once on the game thread, after all content and weapon types are ready.
// An unavailable weapon type disables only the affected entries.
pub fn bind_models(mut catalog: Catalog) -> alloc::sync::Arc<Catalog> {
    use alloc::ffi::CString;
    for (id, def) in &mut catalog.equipment {
        let (Some(model), Some(paths)) = (&mut def.model, &def.resources) else {
            continue;
        };
        let owned = [
            Some(&paths.archive),
            Some(&paths.model),
            paths.offhand_model.as_ref(),
            paths.chain.as_ref(),
            paths.female_model.as_ref(),
            paths.female_chain.as_ref(),
        ]
        .map(|p| p.and_then(|s| CString::new(s.as_bytes()).ok()));
        let [
            archive,
            mesh,
            offhand_model,
            chain,
            female_model,
            female_chain,
        ] = owned
            .each_ref()
            .map(|s| s.as_ref().map_or(core::ptr::null(), |s| s.as_ptr()));
        let descriptor = host::ModelDescriptor {
            kind: model.kind,
            id: if model.registered { model.row } else { 0 },
            archive,
            model: mesh,
            offhand_model,
            chain,
            female_model,
            female_chain,
        };
        model.resource = unsafe { host::register_model(&descriptor) }.unwrap_or_else(|| {
            forge::log::prelude::error!("equipment-newtype: model unavailable for {id}");
            u16::MAX
        });
    }
    alloc::sync::Arc::new(catalog)
}

pub fn visible_model(models: &mut host::Models, slot: usize, model: Model) {
    let Some(handle) = models.visible.get_mut(slot) else {
        return;
    };
    *handle = model.resource;
    if slot == 0 && model.resource == 0 {
        models.weapon_appearance = model.row;
    }
}

pub fn fits_hunter(model: Model) -> bool {
    model.resource != u16::MAX
        && mhgu_sdk::armor::fits_hunter(model.kind, model.row).unwrap_or(true)
}

pub fn registered_slots(model: Model) -> Option<u8> {
    if model.resource == u16::MAX {
        return None;
    }
    if model.resource != 0 {
        return Some(host::registered_style(model.kind)?.limit.slots);
    }
    host::registered(
        model.kind,
        model.row,
        model.variant.unwrap_or_default().into(),
    )
}

pub fn registered_style(model: Model, style: u16) -> Result<host::ExtraStyle> {
    let entry = registered_slots(model)
        .and_then(|_| host::registered_style(model.kind))
        .ok_or("请启用对应扩展武器插件")?;
    if style != 0 && style != entry.id {
        return Err("当前武器不支持该风格".into());
    }
    Ok(entry)
}

fn view(snapshot: &Snapshot, live_hunter: bool) -> Result<host::Outfit> {
    let number = |stat| {
        i16::try_from(snapshot.stats.get(&stat).copied().unwrap_or(0))
            .map_err(|_| "invalid GU stat")
    };
    let mut models = host::Models {
        isolate_traits: true,
        ..Default::default()
    };
    let mut loadout = host::Loadout {
        attack: number(Stat::Attack)?,
        defense: number(Stat::Defense)?,
        affinity: number(Stat::Affinity)?,
        // Only the native table index belongs in cEquip. Extra IDs travel separately.
        style: match snapshot.outfit.style {
            id @ 0..=5 => id as u8,
            10.. => 0,
            _ => return Err("无效狩猎风格".into()),
        },
        sp: snapshot.outfit.sp,
        ..Default::default()
    };
    if !snapshot.equipment_models.contains_key(&Slot::Weapon) {
        return Err("缺少武器型号".into());
    }
    for (i, slot) in SLOTS.iter().enumerate() {
        loadout.parts[i].kind = i as u16;
        let Some(&model) = snapshot.equipment_models.get(slot) else {
            continue;
        };
        let look = snapshot.models.get(slot).copied().unwrap_or(model);
        if look.registered != model.registered || look.kind != model.kind {
            return Err("外观与本体不兼容".into());
        }
        if model.resource == u16::MAX || look.resource == u16::MAX {
            return Err("模型资源不可用，请检查运行时和武器插件".into());
        }
        visible_model(&mut models, i, look);
        let skin = if model.row != look.row || (model.registered && model.resource != look.resource)
        {
            look.row
        } else {
            0
        };
        if live_hunter
            && slot.is_armor()
            && (!fits_hunter(model) || (skin != 0 && !fits_hunter(look)))
        {
            return Err("该防具无法用于当前角色".into());
        }
        if model.registered {
            if i != 0 {
                return Err("扩展武器部位不匹配".into());
            }
            models.weapon = model.resource;
            registered_style(model, snapshot.outfit.style)?;
            if skin != 0 && registered_slots(look).is_none() {
                return Err("请启用对应扩展武器插件".into());
            }
            loadout.parts[0] = host::Part { kind: 7, row: 1 };
            loadout.weapon.registered_kind = model.kind;
            loadout.weapon.registered_id = model.row;
            loadout.weapon.registered_look = skin;
            loadout.weapon.upgrade = model.variant.unwrap_or_default().into();
        } else {
            loadout.parts[i] = host::Part {
                kind: model.kind,
                row: model.row,
            };
            loadout.appearances[i] = skin;
        }
    }
    for (i, element) in RESISTS.into_iter().enumerate() {
        loadout.resistances[i] = number(Stat::Resistance(element))?;
    }
    for (id, stat) in &ATTRIBUTES {
        let Some(&value) = snapshot.stats.get(stat) else {
            continue;
        };
        if loadout.elements[0] != 0 {
            return Err("同一栏有多个属性".into());
        }
        loadout.elements[0] = i16::from(id.id());
        loadout.amounts[0] = i16::try_from(value).map_err(|_| "属性超出范围")?;
    }
    let raw = |stat| snapshot.weapon_stats.get(&stat).copied().unwrap_or(0);
    let level = &mut loadout.weapon.level;
    level.level = 1; // GU expects a one-based index for the single private row.
    level.attack = i16::try_from(raw(Stat::Attack)).map_err(|_| "武器攻击超出范围")?;
    level.affinity = i8::try_from(raw(Stat::Affinity)).map_err(|_| "武器会心超出范围")?;
    level.defense = u8::try_from(raw(Stat::Defense)).map_err(|_| "武器防御超出范围")?;
    level.slots = snapshot
        .weapon_stats
        .keys()
        .filter(|k| matches!(k, Stat::SocketLevel(_)))
        .count()
        .min(3) as u8;
    level.element_value = loadout.amounts[0];
    crate::features::project(&snapshot.weapon, &mut loadout)?;
    for (dst, &art) in loadout.arts.iter_mut().zip(&snapshot.outfit.arts) {
        *dst = art;
    }
    if snapshot.native_skills.len() > loadout.skills.len() {
        return Err("too many native skills".into());
    }
    for (dst, &skill) in loadout.skills.iter_mut().zip(&snapshot.native_skills) {
        *dst = skill;
    }
    for rule in &snapshot.hit_affinity {
        if loadout.min_zone != 0 && loadout.min_zone != rule.min_zone {
            return Err("incompatible affinity conditions".into());
        }
        loadout.min_zone = rule.min_zone;
        loadout.hit_affinity = loadout
            .hit_affinity
            .checked_add(rule.bonus)
            .ok_or("affinity overflow")?;
    }
    use equipment_newtype_core::battle::Trigger;
    if crate::series::enabled(snapshot) {
        loadout.events |= host::ENTER | host::LEAVE | host::DRAW | host::SHEATHE;
    }
    if crate::skills::notices::enabled(snapshot) {
        loadout.events |= host::ENTER | host::LEAVE | host::TICK;
    }
    for binding in &snapshot.effects {
        if matches!(
            binding.effect.action,
            Some(equipment_newtype_core::battle::Action::Reload(_))
        ) {
            return Err("暂不支持装填事件".into());
        }
        loadout.events |= host::ENTER | host::LEAVE;
        if binding.effect.condition.is_some() {
            loadout.events |= host::DRAW | host::SHEATHE;
        }
        if binding.effect.timed() {
            loadout.events |= host::TICK;
        }
        if binding.effect.element_damage_bonus != 0 {
            loadout.events |= host::ELEMENT_DAMAGE;
        }
        loadout.events |= match binding.effect.trigger {
            Some(Trigger::GuardThenMelee) => host::GUARD | host::MELEE,
            Some(Trigger::Guard) => host::GUARD,
            Some(Trigger::MeleeHit) => host::MELEE,
            Some(Trigger::Evade) => return Err("unbound evade event".into()),
            None => 0,
        };
    }
    Ok(host::Outfit {
        view: loadout,
        models,
    })
}

pub fn public_snapshot(session: &Session) -> equipment_newtype_api::Snapshot {
    let mut out = equipment_newtype_api::Snapshot {
        size: size_of::<equipment_newtype_api::Snapshot>() as u32,
        revision: session.revision(),
        ..Default::default()
    };
    if let Some(active) = session.snapshot()
        && host::projected()
    {
        out.active = 1;
        out.instances = SLOTS.map(|slot| active.outfit.equipped.get(&slot).copied().unwrap_or(0));
        out.attack = active.stats.get(&Stat::Attack).copied().unwrap_or(0);
        out.defense = active.stats.get(&Stat::Defense).copied().unwrap_or(0);
        out.affinity = active.stats.get(&Stat::Affinity).copied().unwrap_or(0);
    }
    out
}

fn transact(cost: &Cost, apply: bool) -> Result<()> {
    if cost.materials.len() > 4 {
        return Err("配方素材过多".into());
    }
    let mut recipe = GuRecipe::EMPTY;
    for (dst, (&item, &n)) in recipe.materials.iter_mut().zip(&cost.materials) {
        *dst = Material {
            item,
            quantity: u16::try_from(n).map_err(|_| "素材数量过多")?,
        };
    }
    host::cost(cost.money, recipe, apply)
        .then_some(())
        .ok_or_else(|| "金钱或素材不足".into())
}

fn extra_style(s: &Snapshot, data: &host::Loadout) -> Result<u16> {
    // A registered weapon already binds its controller through its weapon type.
    if data.weapon.registered_kind == 0 && s.outfit.style >= 10 {
        style_limit(data.parts[0].kind, s.outfit.style)?;
        Ok(s.outfit.style)
    } else {
        Ok(0)
    }
}

pub fn title(s: &Snapshot) -> Result<host::Outfit> {
    // Only the SDK has the selected slot's sex. The live hunter may be different.
    let data = view(s, false)?;
    extra_style(s, &data.view)?;
    Ok(data)
}

pub fn activate(snapshot: Option<&Snapshot>) -> Result<()> {
    let applied = if let Some(s) = snapshot {
        let data = view(s, true)?;
        let extra = extra_style(s, &data.view)?;
        host::project_outfit(&data, extra, &crate::skills::project(s))
    } else {
        host::project(None)
    };
    applied
        .then_some(())
        .ok_or_else(|| "模型或狩技不可用".into())
}

pub fn preview(snapshot: Option<&Snapshot>) {
    let target = snapshot.and_then(|snapshot| view(snapshot, true).ok());
    host::preview_outfit(target.as_ref());
}

fn style_limit(kind: u16, style: u16) -> Result<host::ArtLimit> {
    if style <= 5 {
        return Ok(host::art_limit(style as u8));
    }
    host::extra_styles(kind)
        .find(|s| s.id == style)
        .map(|s| s.limit)
        .ok_or_else(|| "当前武器不支持该风格，或风格插件未启用".into())
}

#[derive(Default)]
pub struct Game {
    pub extensions: crate::extensions::Extensions,
    pub free_crafting: bool,
}
impl World for Game {
    fn on_craft(
        &mut self,
        catalog: &Catalog,
        item: &mut equipment_newtype_core::character::Instance,
    ) {
        self.extensions.on_craft(catalog, item)
    }
    fn allows_art(&self, kind: u16, id: u16) -> bool {
        host::allows_art(kind, id)
    }
    fn weapon_style(&self, model: Model, style: u16) -> Result<(u16, u8)> {
        if model.registered {
            let entry = registered_style(model, style)?;
            Ok((entry.id, entry.limit.slots))
        } else {
            Ok((style, style_limit(model.kind, style)?.slots))
        }
    }
    fn rank(&self) -> u16 {
        host::progress()
    }
    fn forge_cost<'a>(&self, recipe: &'a Recipe) -> &'a Cost {
        static FREE: Cost = Cost {
            money: 0,
            materials: alloc::collections::BTreeMap::new(),
        };
        if self.free_crafting {
            &FREE
        } else {
            &recipe.cost
        }
    }
    fn check(&self, cost: &Cost) -> Result<()> {
        transact(cost, false)
    }
    fn activate(&mut self, next: Option<&Snapshot>) -> Result<()> {
        activate(next)
    }
    fn restore(&mut self, previous: Option<&Snapshot>) {
        let _ = activate(previous);
    }
    fn debit(&mut self, cost: &Cost) -> Result<()> {
        transact(cost, true)
    }
    fn sale_capacity(&self) -> Result<u32> {
        let room = MAX_ZENNY
            .checked_sub(host::balance())
            .ok_or("金钱数值异常")?;
        // GU's credit service rejects zero. Still require a live hunter when
        // no wallet write is needed, using the read-only cost check.
        if room == 0 && !host::cost(0, GuRecipe::EMPTY, false) {
            return Err("当前无法出售".into());
        }
        Ok(room)
    }
    fn check_credit(&self, money: u32) -> Result<()> {
        host::credit(money, false)
            .then_some(())
            .ok_or_else(|| "出售后将超过金钱上限".into())
    }
    fn credit(&mut self, money: u32) -> Result<()> {
        host::credit(money, true)
            .then_some(())
            .ok_or_else(|| "出售未完成".into())
    }
}
