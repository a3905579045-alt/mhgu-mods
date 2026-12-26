//! Translate a resolved personal loadout to GU units at the SDK boundary.
use equipment_newtype_core::{
    Result,
    character::Slot,
    content::Cost,
    loadout::Snapshot,
    session::{Session, World},
    stat::{Ailment, Channel, Element, Stat, Stats},
};
use mhgu_sdk::{
    equipment_session as host,
    weapon::{
        Element as GuElement,
        trade::{Material, Recipe},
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
    for (index, ch) in [Channel::Primary, Channel::Secondary]
        .into_iter()
        .enumerate()
    {
        let key = match GuElement::from_raw(values.elements[index] as u8) {
            GuElement::FIRE => Stat::Element(ch, Element::Fire),
            GuElement::WATER => Stat::Element(ch, Element::Water),
            GuElement::THUNDER => Stat::Element(ch, Element::Thunder),
            GuElement::ICE => Stat::Element(ch, Element::Ice),
            GuElement::DRAGON => Stat::Element(ch, Element::Dragon),
            GuElement::POISON => Stat::Ailment(ch, Ailment::Poison),
            GuElement::PARALYSIS => Stat::Ailment(ch, Ailment::Paralysis),
            GuElement::SLEEP => Stat::Ailment(ch, Ailment::Sleep),
            GuElement::BLAST => Stat::Ailment(ch, Ailment::Blast),
            _ => continue,
        };
        stats.insert(key, i32::from(values.amounts[index]));
    }
    stats
}

fn view(snapshot: &Snapshot) -> Result<host::Loadout> {
    let number = |stat| {
        i16::try_from(snapshot.stats.get(&stat).copied().unwrap_or(0))
            .map_err(|_| "invalid GU stat")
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
    let base = *snapshot
        .equipment_models
        .get(&Slot::Weapon)
        .ok_or("缺少武器型号")?;
    for (i, slot) in SLOTS.iter().enumerate() {
        loadout.parts[i].kind = i as u16;
        let Some(&model) = snapshot.equipment_models.get(slot) else {
            continue;
        };
        let look = snapshot.models.get(slot).copied().unwrap_or(model);
        if model.level != 0
            || look.level != 0
            || look.registered != model.registered
            || look.kind != model.kind
        {
            return Err("外观与本体不兼容".into());
        }
        let skin = if model.row != look.row { look.row } else { 0 };
        if model.registered {
            if i != 0 || snapshot.outfit.style != 0 {
                return Err("扩展武器使用专用风格".into());
            }
            let upgrade = snapshot.weapon_level.checked_sub(1).ok_or("武器等级无效")?;
            if host::registered(model.kind, model.row, upgrade).is_none()
                || (skin != 0 && host::registered(model.kind, skin, 0).is_none())
            {
                return Err("请启用对应扩展武器插件".into());
            }
            loadout.parts[0] = host::Part { kind: 7, row: 1 };
            loadout.weapon.registered_kind = model.kind;
            loadout.weapon.registered_id = model.row;
            loadout.weapon.registered_look = skin;
            loadout.weapon.upgrade = upgrade;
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
    for (stat, &value) in &snapshot.stats {
        let (channel, element) = match stat {
            Stat::Element(ch, element) => (
                ch,
                match element {
                    Element::Fire => GuElement::FIRE,
                    Element::Water => GuElement::WATER,
                    Element::Thunder => GuElement::THUNDER,
                    Element::Dragon => GuElement::DRAGON,
                    Element::Ice => GuElement::ICE,
                },
            ),
            Stat::Ailment(ch, status) => (
                ch,
                match status {
                    Ailment::Poison => GuElement::POISON,
                    Ailment::Paralysis => GuElement::PARALYSIS,
                    Ailment::Sleep => GuElement::SLEEP,
                    Ailment::Blast => GuElement::BLAST,
                },
            ),
            _ => continue,
        };
        let hand = usize::from(*channel == Channel::Secondary);
        if loadout.elements[hand] != 0 {
            return Err("同一栏有多个属性".into());
        }
        loadout.elements[hand] = i16::from(element.id());
        loadout.amounts[hand] = i16::try_from(value).map_err(|_| "属性超出范围")?;
    }
    let data = &snapshot.weapon;
    let w = &mut loadout.weapon;
    let raw = |stat| snapshot.weapon_stats.get(&stat).copied().unwrap_or(0);
    w.named = data.named;
    w.negative_affinity = data.negative_affinity;
    w.special = data.special;
    w.sharpness = data.ends;
    w.insect = data.insect;
    w.extra = data.extra;
    let level = &mut w.level;
    level.level = u8::try_from(snapshot.weapon_level).map_err(|_| "无效武器等级")?;
    level.attack = i16::try_from(raw(Stat::Attack)).map_err(|_| "武器攻击超出范围")?;
    level.affinity = i8::try_from(raw(Stat::Affinity)).map_err(|_| "武器会心超出范围")?;
    level.defense = u8::try_from(raw(Stat::Defense)).map_err(|_| "武器防御超出范围")?;
    level.slots = snapshot
        .weapon_stats
        .keys()
        .filter(|k| matches!(k, Stat::SocketLevel(_)))
        .count()
        .min(3) as u8;
    level.kire_type = data.curve;
    level.kire_level = data.level;
    level.element_value = loadout.amounts[0];
    level.element_value2_or_extra = data.value;
    if !base.registered && base.kind == 18 {
        w.extra = loadout.elements[1] as u8;
        level.element_value2_or_extra = loadout.amounts[1];
    }
    level.arc_shot = data.arc;
    level.charge_levels = data.charges;
    level.charge_shots = data.shots;
    level.coatings = data.coatings;
    if let Some(g) = &data.gun {
        w.modifications = g.modifications;
        level.deviation = g.deviation;
        level.reload_speed = g.reload;
        level.recoil = g.recoil;
        level.special_shots = g.special;
        level.unique_shell = g.internal;
        level.unique_have_shell_count = g.carry;
        level.unique_shell_count = g.magazine;
        level.load_shell_count = g.capacity;
        level.load_enable_shell = g.enabled;
    }
    for (out, (tag, value)) in w.parameters.iter_mut().zip(&data.parameters) {
        out.key = u32::from_le_bytes(tag.as_bytes().try_into().map_err(|_| "无效武器参数")?);
        out.value = *value;
    }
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
    Ok(loadout)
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
    let mut recipe = Recipe::EMPTY;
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

pub fn activate(snapshot: Option<&Snapshot>) -> Result<()> {
    let target = snapshot.map(view).transpose()?;
    let applied = match (snapshot, target.as_ref()) {
        (Some(s), Some(data)) if s.outfit.style >= 10 => {
            style_limit(data.parts[0].kind, s.outfit.style)?;
            host::project_style(data, s.outfit.style)
        }
        _ => host::project(target.as_ref()),
    };
    applied
        .then_some(())
        .ok_or_else(|| "模型或狩技不可用".into())
}

pub fn preview(snapshot: Option<&Snapshot>) {
    let target = snapshot.and_then(|snapshot| view(snapshot).ok());
    host::preview(target.as_ref());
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

pub struct Game;
impl World for Game {
    fn allows_art(&self, kind: u16, id: u16) -> bool {
        host::allows_art(kind, id)
    }
    fn weapon_slots(
        &self,
        model: equipment_newtype_core::content::Model,
        level: u16,
        style: u16,
    ) -> Result<u8> {
        if model.registered {
            host::registered(model.kind, model.row, level.saturating_sub(1))
                .ok_or_else(|| "请启用对应扩展武器插件".into())
        } else {
            Ok(style_limit(model.kind, style)?.slots)
        }
    }
    fn rank(&self) -> u16 {
        host::progress()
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
