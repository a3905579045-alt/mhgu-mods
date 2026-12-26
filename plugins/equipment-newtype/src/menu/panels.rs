//! Game-thread controller. Only a settled, immutable drawing crosses into Forge.
use super::{A, B, jewel_name, material, place, skill_name, stat_name};
use crate::game::{Game, SLOTS};
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use equipment_newtype_core::{
    Result,
    character::{ArmorAppearances, ArmorPreset, Id, Save, Slot, System as Ruleset},
    content::{Catalog, Decoration, Product},
    loadout::Snapshot,
    session::{Command, Preview, Session},
    stat::Stat,
};
use mhgu_sdk::equipment_session as host;
use mhgu_ui::{ConfirmChoice, ConfirmModal, Version, canvas::Canvas};

mod fitting;
mod naming;
mod navigation;
mod transactions;

mod extensions;
mod feedback;
mod focus;
use focus::list_step;
mod gear;
pub(crate) mod icons;
pub(crate) mod overlay;
mod paint;
pub(super) mod pointer;
pub(super) use paint::warning_frame;
mod rows;
mod skills;
mod styles;
mod tree;
mod workshop;
use workshop::{Category, Operation, Section};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum View {
    #[default]
    Equipment,
    Actions,
    Replace,
    Slots,
    Jewels,
    WeaponLook,
    Sets,
    SetMenu,
    Record,
    Armor,
    Fitting,
    ArmorPresets,
    ArmorMenu(usize),
    Stock,
    Sale,
    Status,
    Forge,
    Categories(Section),
    Craft(Category),
    ForgeArmor,
    Tree(Category),
    MakeJewels(usize),
    Workshop(Category, Operation),
    Modify(Id, Operation),
    Traits(Id),
    Style,
    PickStyle,
    Arts(usize),
    System,
    Help,
}
use View::*;

const TABS: [(View, &str); 6] = [
    (Equipment, "更换装备"),
    (Sets, "装备组合"),
    (Armor, "防具幻化"),
    (Stock, "装饰品"),
    (Forge, "铁匠工房"),
    (System, "切换系统"),
];
const PARTS: [&str; 7] = ["武器", "头部", "身体", "腕部", "腰部", "脚部", "护石"];
const X: u32 = 0x1000;
const Y: u32 = 0x8000;
// GU 3DE4F8 passes menu bits through. 162AA24 maps them to gameplay
// 400/40/200/800. Do not use the hunter's remapped combat buttons here.
const L: u32 = 0x100;
const R: u32 = 0x200;
const ZL: u32 = 0x400;
const ZR: u32 = 0x800;
const UP: u32 = 0x10;
const RIGHT: u32 = 0x20;
const DOWN: u32 = 0x40;
const LEFT: u32 = 0x80;
const PAGE: usize = 7;

#[derive(Clone, Default)]
enum Intent {
    #[default]
    None,
    Go(View),
    Commit(Command),
    Hole(u16),
    Sell,
    Wear(ArmorAppearances),
    NameArmor,
}

#[derive(Default)]
struct Entry {
    label: String,
    intent: Intent,
    gear: Option<Id>,
    jewel: Option<String>,
    badge: String,
    current: bool,
    disabled: bool,
}
impl Entry {
    fn new(label: impl Into<String>, intent: Intent) -> Self {
        Self {
            label: label.into(),
            intent,
            ..Self::default()
        }
    }
    fn go(label: impl Into<String>, view: View) -> Self {
        Self::new(label, Intent::Go(view))
    }
    fn plan(label: impl Into<String>, cmd: Command) -> Self {
        Self::new(label, Intent::Commit(cmd))
    }
    fn recipe(&self) -> Option<&str> {
        match &self.intent {
            Intent::Commit(Command::Forge { recipe, .. }) => Some(recipe),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Cursor {
    view: View,
    index: usize,
    right_index: usize,
    on_right: bool,
    sources: bool,
    // Remember a candidate when the user moves back to its parent column.
    candidate: Option<usize>,
}

enum Question {
    Confirm(String),
    Wear { item: String, removes_arts: bool },
}

fn removes_arts(session: &Session, preview: &Preview) -> bool {
    match (session.snapshot(), preview.snapshot()) {
        (Some(a), Some(b)) => a
            .outfit
            .arts
            .iter()
            .enumerate()
            .any(|(i, &id)| id != 0 && b.outfit.arts.get(i).copied().unwrap_or_default() == 0),
        _ => false,
    }
}

#[derive(Default)]
pub(crate) struct Panels {
    extensions: extensions::Registry,
    icons: gear::Icons,
    peer: Option<paint::peer::Peer>,
    setup: styles::Setup,
    tree: tree::State,
    armor_grid: workshop::ArmorGrid,
    active: bool,
    origin: u32,
    equipment_details: bool,
    current: Cursor,
    parents: Vec<Cursor>,
    skill_rows: Vec<skills::SkillRow>,
    categories: Vec<Vec<Entry>>,
    rows: Vec<Entry>,
    preview: Option<Preview>,
    display: Option<Snapshot>,
    problem: Option<String>,
    notice: Option<String>,
    question: Option<ConfirmModal<Question>>,
    stats: bool,
    stats_page: usize,
    tab: Option<usize>,
    socket: u16,
    draft: ArmorAppearances,
    draft_preset: Option<usize>,
    quantity: u32,
    name: String,
    rename: bool,
    detail_page: usize,
    changes: Vec<equipment_newtype_core::view::Row>,
    saved_revision: u64,
    limited: bool,
    live: Option<host::StatusValues>,
    native: Option<host::NativeStatus>,
    vitals: Option<(u16, u16)>,
}

fn circle(index: usize, step: isize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (index as isize + step).rem_euclid(len as isize) as usize
    }
}

impl Panels {
    pub(crate) fn open(&self) -> bool {
        self.active
    }
    pub(crate) fn in_scene(&self, event: u32) -> bool {
        let origin = if event == host::INPUT {
            self.origin
        } else {
            event
        };
        matches!(origin, host::STATUS | host::SMITHY | host::SHOP)
    }
    pub(crate) fn reset(&mut self) {
        *self = Self {
            extensions: core::mem::take(&mut self.extensions),
            ..Self::default()
        };
    }
    pub(crate) fn close(&mut self, session: &mut Session) {
        if self.open() {
            session.cancel();
            if self.origin != host::STATUS {
                crate::game::preview(None);
            }
            let icons = core::mem::take(&mut self.icons);
            self.reset();
            self.icons = icons;
            overlay::hide();
        }
    }
    fn view(&self) -> View {
        self.current.view
    }
    fn selected(&self) -> Option<&Entry> {
        self.rows.get(self.current.index)
    }
    fn tuning_weapon(&self) -> Option<Id> {
        let Modify(id, Operation::Augment) = self.view() else {
            return None;
        };
        matches!(
            self.parents.last()?.view,
            Workshop(Category::Weapon { .. }, _)
        )
        .then_some(id)
    }
    fn parent(&self, view: View) -> usize {
        if self.view() == view {
            self.current.index
        } else {
            self.parents
                .iter()
                .rev()
                .find(|p| p.view == view)
                .map_or(0, |p| p.index)
        }
    }
    fn part_index(&self) -> usize {
        if self.view() == Status {
            self.current.index
        } else {
            self.parent(Equipment)
        }
    }
    fn slot(&self) -> Slot {
        SLOTS[self.part_index()]
    }
    fn worn(&self, save: &Save) -> Option<Id> {
        save.outfit.equipped.get(&self.slot()).copied()
    }
    fn snapshot<'s>(&'s self, session: &'s Session) -> Option<&'s Snapshot> {
        if self.view() == System && self.current.index == 0 {
            return None;
        }
        self.display
            .as_ref()
            .or_else(|| self.preview.as_ref().and_then(Preview::snapshot))
            .or_else(|| session.snapshot())
    }
    fn status_overview(&self) -> bool {
        self.view() == Status && self.current.on_right
    }
    fn stats_allowed(&self, session: &Session) -> bool {
        if self.status_overview() {
            return self.stats_pages(session) != 0;
        }
        if self.native.is_some() {
            return true;
        }
        if matches!(self.view(), ForgeArmor | Tree(_)) {
            return self.display.is_some();
        }
        if self.snapshot(session).is_none() {
            return false;
        }
        matches!(
            self.view(),
            Equipment
                | Slots
                | Jewels
                | Replace
                | Sets
                | Record
                | Status
                | Forge
                | Workshop(..)
                | Modify(..)
                | Craft(_)
                | System
        )
    }
    fn cancel_selected(&self) -> bool {
        self.question
            .as_ref()
            .is_some_and(|q| q.selected == ConfirmChoice::Cancel)
    }

    fn refresh_status(&mut self) -> bool {
        let current = self.view() == Status
            || (self.stats && matches!(self.view(), Equipment | Slots | Record | Forge));
        let live = if current {
            host::status_values()
        } else {
            self.native.map(|v| v.stats)
        };
        let vitals = if self.stats || self.status_overview() {
            self.native
                .map(|v| (v.health, v.stamina))
                .or_else(host::vitals)
        } else {
            None
        };
        let changed = self.live != live || self.vitals != vitals;
        self.live = live;
        self.vitals = vitals;
        changed
    }

    pub(crate) fn input(
        &mut self,
        session: &mut Session,
        catalog: &Catalog,
        event: u32,
        keys: u32,
        flags: u32,
    ) -> u32 {
        let place = place(flags);
        session.set_place(place);
        let changed = self.saved_revision != session.revision();
        let pointer = overlay::pointer(keys != 0 || event != host::INPUT || changed);
        if event == host::INPUT && !changed && keys == 0 && pointer.is_none() {
            if self.refresh_status() {
                overlay::show(self.paint(session, catalog));
            } else {
                overlay::touch();
            }
            return host::OVERLAY;
        }
        let restricted = !place.may_edit();
        let key = [B, A, X, Y, L, R, ZL, ZR, UP, DOWN, LEFT, RIGHT]
            .into_iter()
            .find(|k| keys & k != 0)
            .unwrap_or(0);
        let before = self.feedback_state();
        let result = if event != host::INPUT || changed {
            if event != host::INPUT {
                self.origin = event;
                self.equipment_details =
                    event == host::STATUS && flags & host::EQUIPMENT_DETAILS != 0;
                self.active = true;
            }
            self.saved_revision = session.revision();
            self.limited = restricted;
            let start = match self.origin {
                host::OPEN => System,
                host::STATUS => Status,
                host::SMITHY | host::SHOP => Forge,
                _ => Equipment,
            };
            self.root(start, 0, session, catalog).map(|_| host::OVERLAY)
        } else if restricted && self.origin != host::STATUS {
            Ok(if keys & B != 0 || pointer.is_some_and(pointer::back) {
                if self.origin == host::OPEN {
                    host::DISMISS
                } else {
                    host::PASS
                }
            } else {
                host::OVERLAY
            })
        } else {
            if let Some(action) = pointer {
                self.point(action, session, catalog)
            } else {
                self.navigate(key, session, catalog)
            }
        };
        if event == host::OPEN && matches!(result, Ok(host::OVERLAY)) {
            mhgu_sdk::sound::MenuSound::Open.play();
        } else if event == host::INPUT
            && !changed
            && let Some(sound) = self.feedback(before, key, pointer, &result)
        {
            sound.play();
        }
        match result {
            Ok(reply) if reply != host::OVERLAY => {
                self.close(session);
                return if pointer.is_some() && reply == host::PASS {
                    host::BACK
                } else {
                    reply
                };
            }
            Err(err) => self.notice = Some(err),
            _ => {}
        }
        self.saved_revision = session.revision();
        self.refresh_status();
        if self.origin != host::STATUS {
            self.update_fitting(session);
        }
        overlay::show(self.paint(session, catalog));
        host::OVERLAY
    }

    fn update_fitting(&self, session: &Session) {
        let fitting = matches!(
            self.view(),
            Armor
                | ArmorMenu(_)
                | Fitting
                | ArmorPresets
                | WeaponLook
                | Replace
                | Sets
                | SetMenu
                | Modify(..)
                | Workshop(..)
                | Craft(_)
                | ForgeArmor
                | Tree(_)
                | Traits(_)
        );
        crate::game::preview(if fitting {
            self.snapshot(session)
        } else {
            None
        });
    }
}
