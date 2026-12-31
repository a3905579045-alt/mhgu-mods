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
    session::{Command, Preview, Session, World},
    stat::Stat,
};
use mhgu_sdk::equipment_session as host;
use mhgu_ui::{ConfirmChoice, ConfirmModal, Version, canvas::Canvas};

mod fitting;
mod naming;
pub(crate) use naming::NAME_LIMIT;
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
    Box,
    BoxMenu,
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
    ArmorSets,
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
    AugmentGroups(Id),
    Modify(Id, Operation),
    Traits(Id),
    Style,
    PickStyle,
    Arts(usize),
    System,
    Help,
}
use View::*;

const TABS: [(View, &str); 7] = [
    (Equipment, "更换装备"),
    (Box, "装备箱"),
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
// Virtual pointer-only button codes for direct filter pill and widget clicks.
const BOX_FILTER_BASE: u32 = 0x0100_0000;
const STOCK_FILTER_BASE: u32 = 0x0200_0000;
const REPLACE_SORT_BASE: u32 = 0x0300_0000;
const JEWEL_FILTER_BASE: u32 = 0x0400_0000;
const DIRECT_SOCKET_BASE: u32 = 0x0500_0000;
const SALE_STEP_BASE: u32 = 0x0600_0000;
const DIRECT_RANGED: u32 = 0x0700_0000;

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
    NamePreset,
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
    sort: u8,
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
    game: Game,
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
    socket_item: Option<Id>,
    socket_part: usize,
    socket_cap: u16,
    jewel_filter: u8,
    box_filter: u8,
    box_item: Option<Id>,
    armor_set_tryon: bool,
    has_sockets: bool,
    draft: ArmorAppearances,
    draft_preset: Option<usize>,
    sale_jewel: String,
    quantity: u32,
    name: String,
    rename: bool,
    editor: Option<mhgu_sdk::keyboard::Inline>,
    detail_page: usize,
    augment_title: Option<String>,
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
    fn removing(&self) -> Option<Id> {
        match self.selected()?.intent {
            Intent::Commit(Command::Unequip(id)) => Some(id),
            _ => None,
        }
    }
    fn tuning_weapon(&self) -> Option<Id> {
        if let AugmentGroups(id) = self.view() {
            return Some(id);
        }
        let Modify(id, Operation::Augment) = self.view() else {
            return None;
        };
        let parent = self.parents.last()?.view;
        matches!(
            parent,
            Workshop(Category::Weapon { .. }, _) | BoxMenu | AugmentGroups(_)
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
        } else if matches!(self.view(), Slots | Jewels) {
            self.socket_part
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
    fn active_gear(&self, save: &Save) -> Option<Id> {
        match self.view() {
            Slots => self
                .selected()
                .and_then(|r| r.gear)
                .or_else(|| self.worn(save)),
            Jewels => self.socket_item.or_else(|| self.worn(save)),
            _ => self.worn(save),
        }
    }
    fn active_sort(&self, view: View) -> u8 {
        if self.view() == view {
            self.current.sort
        } else {
            self.parents
                .iter()
                .rev()
                .find(|p| p.view == view)
                .map_or(0, |p| p.sort)
        }
    }
    fn sort_modes_for(&self, view: View) -> &'static [&'static str] {
        match view {
            Box => &["默认", "按攻防", "按孔位", "按卖价"],
            Replace => match self.slot() {
                Slot::Weapon => &["默认", "仅同类", "按攻击", "按会心", "按孔位"],
                Slot::Charm => &["默认", "按孔位", "按名称"],
                _ => &["默认", "按防御", "按孔位", "按名称"],
            },
            Stock => &[
                "默认",
                "按孔级",
                "按数量",
                "4级珠",
                "3级珠",
                "2级珠",
                "1级珠",
            ],
            _ => &[],
        }
    }
    fn sort_modes(&self) -> &'static [&'static str] {
        self.sort_modes_for(self.view())
    }
    fn sort_label_for(&self, view: View) -> Option<&'static str> {
        let modes = self.sort_modes_for(view);
        let i = usize::from(self.active_sort(view));
        (i > 0 && i < modes.len()).then(|| modes[i])
    }
    fn sort_label(&self) -> Option<&'static str> {
        self.sort_label_for(self.view())
    }
    fn next_sort(&mut self) -> bool {
        let len = self.sort_modes().len();
        if len <= 1 {
            return false;
        }
        self.current.sort = ((usize::from(self.current.sort) + 1) % len) as u8;
        true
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
    fn ranged_title(&self, session: &Session) -> Option<&'static str> {
        crate::features::ranged_title(&self.snapshot(session)?.weapon)
    }
    fn stats_allowed(&self, session: &Session) -> bool {
        if self.status_overview() {
            return self.stats_pages(session) != 0;
        }
        if self.native.is_some() {
            return true;
        }
        if matches!(
            self.view(),
            ForgeArmor | Tree(_) | Craft(Category::Weapon { .. })
        ) {
            return self.display.is_some();
        }
        if self.snapshot(session).is_none() {
            return false;
        }
        if self.view() == Actions {
            return self.removing().is_some();
        }
        matches!(
            self.view(),
            Equipment
                | Box
                | Slots
                | Jewels
                | Replace
                | Sets
                | Record
                | Status
                | Forge
                | Workshop(..)
                | AugmentGroups(_)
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
        // Sample Forge once on the game thread. A changed price invalidates
        // the current quote, never the separate equip prompt after delivery.
        let free = overlay::free_crafting();
        let repriced = free != self.game.free_crafting;
        self.game.free_crafting = free;
        let pointer = overlay::pointer(keys != 0 || event != host::INPUT || changed || repriced);
        if self.editor.is_some() {
            if event == host::INPUT && !changed && place.may_edit() {
                self.edit_name(keys, pointer, session, catalog);
                return host::OVERLAY;
            }
            self.editor = None;
        }
        if event == host::INPUT && !changed && !repriced && keys == 0 && pointer.is_none() {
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
                host::ROOT if flags & host::EQUIPMENT_SETS != 0 => Sets,
                host::ROOT if flags & host::STYLE_AND_ARTS != 0 => Style,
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
        } else if repriced
            && self.selected().and_then(Entry::recipe).is_some()
            && !matches!(
                self.question.as_ref().map(|q| &q.command),
                Some(Question::Wear { .. })
            )
        {
            self.question = None;
            self.notice = None;
            self.refresh(session, catalog);
            Ok(host::OVERLAY)
        } else if let Some(action) = pointer {
            self.point(action, session, catalog)
        } else {
            self.navigate(key, session, catalog)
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
        // Recomp exposes optional Forge mouse imports and implements text
        // entry only for GU's inline keyboard. Keep ShowKeyboard on Switch.
        if self.rename && mhgu_sdk::mouse::available() {
            self.rename = false;
            match mhgu_sdk::keyboard::Inline::open(&self.name, NAME_LIMIT) {
                Ok(editor) => self.editor = Some(editor),
                Err(error) => self.notice = Some(naming::message(error).into()),
            }
        }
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
            Box | BoxMenu
                | Armor
                | ArmorSets
                | ArmorMenu(_)
                | Fitting
                | ArmorPresets
                | WeaponLook
                | Replace
                | Sets
                | SetMenu
                | AugmentGroups(_)
                | Modify(..)
                | Workshop(..)
                | Craft(_)
                | ForgeArmor
                | Tree(_)
                | Traits(_)
        );
        crate::game::preview(if fitting || self.removing().is_some() {
            self.snapshot(session)
        } else {
            None
        });
    }
}
