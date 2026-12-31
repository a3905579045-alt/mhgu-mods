//! The left pane edits the equipped style and its slots. Only the focused
//! picker creates a transaction. Hovering the overview never equips anything.
use super::*;
use equipment_newtype_core::content::Model as EquipmentModel;

struct StyleInfo {
    id: u16,
    name: String,
    description: String,
    limit: host::ArtLimit,
}

impl From<host::ExtraStyle> for StyleInfo {
    fn from(s: host::ExtraStyle) -> Self {
        Self {
            id: s.id,
            name: s.name.to_string_lossy().into_owned(),
            description: s.details.to_string_lossy().into_owned(),
            limit: s.limit,
        }
    }
}

pub(super) struct Choice<'a> {
    pub name: &'a str,
    pub current: bool,
    pub art: Option<u16>,
}

#[derive(Default)]
pub(super) struct Setup {
    styles: Vec<StyleInfo>,
    equipped: usize,
    unlocked: Vec<(u16, String)>,
    arts: Vec<u16>,
    sp: u8,
}

// GU 561270 displays Valor (5) ahead of Alchemy (4).
const NATIVE: [(u8, &str, &str); 6] = [
    (0, "公会", "保留武器的基本招式，能灵活搭配两种狩技。"),
    (1, "强袭", "简化部分招式，更容易积蓄狩技槽。"),
    (2, "空战", "向前回避时可踏着怪物跃起，衔接空中攻击。"),
    (3, "武士道", "在攻击命中前回避或防御，抓住时机反击。"),
    (5, "勇气", "纳刀时可化解来袭的攻击，积满勇气槽后强化招式。"),
    (4, "炼金", "使用炼金桶调合特殊道具，为同伴提供支援。"),
];

// The equipped row follows the committed weapon, even while trying on
// another type. Reading its label does not enumerate unlocked Hunter Arts.
pub(super) fn equipped_name(loadout: &Snapshot) -> Option<String> {
    let weapon = loadout.equipment_models.get(&Slot::Weapon)?;
    let id = loadout.outfit.style;
    let mut label = name(*weapon, id)?;
    if !weapon.registered && id <= 5 {
        label.push_str("风格");
    }
    Some(label)
}

pub(super) fn name(model: EquipmentModel, id: u16) -> Option<String> {
    if model.registered {
        let style = host::registered_style(model.kind)?;
        return Some(style.name.to_string_lossy().into_owned());
    }
    native_name(model.kind, id)
}

pub(super) fn native_name(kind: u16, id: u16) -> Option<String> {
    if let Some((_, name, _)) = NATIVE.iter().find(|(n, _, _)| u16::from(*n) == id) {
        return Some((*name).into());
    }
    host::extra_styles(kind)
        .find(|s| s.id == id)
        .map(|s| s.name.to_string_lossy().into_owned())
}

impl Setup {
    pub(super) fn read(session: &Session) -> Result<Self> {
        let loadout = session.snapshot().ok_or("装备不可用")?;
        let weapon = loadout
            .equipment_models
            .get(&Slot::Weapon)
            .ok_or("请先装备武器")?;
        let mut styles = Vec::new();
        let (kind, selected) = if weapon.registered {
            let style = crate::game::registered_style(*weapon, loadout.outfit.style)?;
            let id = style.id;
            styles.push(style.into());
            (0, id)
        } else {
            styles.extend(NATIVE.iter().map(|&(id, name, description)| StyleInfo {
                id: id.into(),
                name: name.into(),
                description: description.into(),
                limit: host::art_limit(id),
            }));
            styles.extend(host::extra_styles(weapon.kind).map(StyleInfo::from));
            (weapon.kind, loadout.outfit.style)
        };
        let equipped = styles
            .iter()
            .position(|s| s.id == selected)
            .ok_or("该风格不可用")?;
        let mut arts = loadout.outfit.arts.clone();
        arts.resize(usize::from(styles[equipped].limit.slots), 0);
        Ok(Self {
            styles,
            equipped,
            unlocked: host::hunter_arts(kind).collect(),
            arts,
            sp: loadout.outfit.sp,
        })
    }

    pub(super) fn overview(&self) -> Vec<Entry> {
        let mut rows = vec![Entry::go(&self.styles[self.equipped].name, PickStyle)];
        for (i, &art) in self.arts.iter().enumerate() {
            let label = self
                .unlocked
                .iter()
                .find(|p| p.0 == art)
                .map_or("空", |p| p.1.as_str());
            rows.push(Entry::go(label, Arts(i)));
        }
        rows
    }

    fn command(&self, index: usize, mut arts: Vec<u16>, sp: u8) -> Command {
        let style = &self.styles[index];
        arts.resize(usize::from(style.limit.slots), 0);
        let mut mask = sp & ((1u8 << arts.len()) - 1);
        while mask.count_ones() > u32::from(style.limit.sp) {
            mask &= !(1 << mask.ilog2());
        }
        Command::Style {
            style: style.id,
            arts,
            sp: mask,
        }
    }

    pub(super) fn choices(&self, view: View) -> Vec<Choice<'_>> {
        match view {
            PickStyle => self
                .styles
                .iter()
                .enumerate()
                .map(|(i, s)| Choice {
                    name: &s.name,
                    current: self.equipped == i,
                    art: None,
                })
                .collect(),
            Arts(i) => self
                .unlocked
                .iter()
                .filter(|(id, _)| *id == self.arts[i] || !self.arts.contains(id))
                .map(|(id, name)| Choice {
                    name,
                    current: *id == self.arts[i],
                    art: Some(*id),
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn options(&self, view: View) -> Vec<Entry> {
        self.choices(view)
            .into_iter()
            .enumerate()
            .map(|(index, choice)| {
                let mut arts = self.arts.clone();
                let cmd = if let (Arts(i), Some(id)) = (view, choice.art) {
                    arts[i] = id;
                    let sp = if choice.current {
                        self.sp
                    } else {
                        self.sp & !(1 << i)
                    };
                    self.command(self.equipped, arts, sp)
                } else {
                    self.command(index, arts, self.sp)
                };
                Entry {
                    current: choice.current,
                    ..Entry::plan(choice.name, cmd)
                }
            })
            .collect()
    }

    pub(super) fn empty(&self, i: usize) -> bool {
        self.arts[i] == 0
    }

    pub(super) fn info(&self, candidate: Option<usize>) -> (&str, &str, host::ArtLimit) {
        let s = &self.styles[candidate.unwrap_or(self.equipped)];
        (&s.name, &s.description, s.limit)
    }
    pub(super) fn sp(&self, i: usize) -> bool {
        self.sp & (1 << i) != 0
    }
    pub(super) fn sp_action(&self, i: usize) -> Option<&'static str> {
        if self.arts[i] == 0 {
            None
        } else if self.sp(i) {
            Some("取消 SP")
        } else if self.sp.count_ones() < u32::from(self.styles[self.equipped].limit.sp) {
            Some("设为 SP")
        } else {
            None
        }
    }
}

impl Model {
    pub(super) fn art_slot(&self) -> Option<usize> {
        if self.view() == Style
            && let Intent::Go(Arts(i)) = self.selected()?.intent
            && self.setup.arts[i] != 0
        {
            Some(i)
        } else {
            None
        }
    }

    pub(super) fn edit_art(
        &mut self,
        key: u32,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<Effect> {
        let Some(i) = self.art_slot() else {
            return Ok(Effect::Redraw);
        };
        self.current.candidate = None;
        let setup = &self.setup;
        let mut arts = setup.arts.clone();
        let sp = match key {
            X if setup.sp_action(i).is_some() => setup.sp ^ (1 << i),
            Y => {
                arts[i] = 0;
                setup.sp & !(1 << i)
            }
            _ => return Ok(Effect::Redraw),
        };
        self.preview = Some(session.preview(setup.command(setup.equipped, arts, sp), &self.game)?);
        self.commit(session, catalog)
    }
}
