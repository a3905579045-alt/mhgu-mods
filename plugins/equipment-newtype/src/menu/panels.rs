//! Menu model and selection rules. Input and rendering are independent of each other.
use super::{A, B, jewel_name, material, place, skill_name, stat_name};
use crate::game::{Game, SLOTS};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    sync::Arc,
    vec,
    vec::Vec,
};
use equipment_newtype_core::{
    Result,
    character::{ArmorAppearances, ArmorPreset, Id, NAME_LIMIT, Save, Slot, System as Ruleset},
    content::{Catalog, Cost, Decoration, Panel, Product},
    loadout::Snapshot,
    session::{Command, Preview, Session, World},
    stat::{Stat, Stats},
    weapon::offhand::Attribute,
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
mod peer;
mod runtime;
mod ui;
mod update;
use update::Effect;
pub(crate) use update::Msg;
pub(super) mod pointer;
pub(super) use ui::warning_frame;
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
const BOX_COLS: usize = 7;
const BOX_FILTERS: [&str; 8] = [
    "全部", "武器", "头部", "身体", "腕部", "腰部", "脚部", "护石",
];

const STOCK_COLS: usize = 6;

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
    Extension(crate::extensions::Action),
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
pub(crate) struct Model {
    pub(crate) game: Game,
    icons: gear::Icons,
    peer: Option<peer::Peer>,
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
    dialog: Option<Arc<overlay::Dialog>>,
    keyboard: Option<naming::TextInput>,
    detail_page: usize,
    augment_title: Option<String>,
    changes: Vec<equipment_newtype_core::view::Row>,
    saved_revision: u64,
    limited: bool,
    live: Option<host::StatusValues>,
    native: Option<host::NativeStatus>,
    vitals: Option<(u16, u16)>,
}

// A short-lived borrow for a single draw. Populate the panel cache before
// borrowing the session immutably, without copying the save or inventory.
struct Data<'a> {
    session: &'a Session,
    catalog: &'a Catalog,
    panels: BTreeMap<Id, Arc<Panel>>,
    balance: u32,
    cost: Option<&'a Cost>,
    materials: BTreeMap<u16, (String, u32)>,
    snapshot: Option<&'a Snapshot>,
    live: Option<Stats>,
    offhand: Option<Attribute>,
}

fn circle(index: usize, step: isize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (index as isize + step).rem_euclid(len as isize) as usize
    }
}

impl Model {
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
            game: Game {
                extensions: core::mem::take(&mut self.game.extensions),
                ..Game::default()
            },
            ..Self::default()
        };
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
    fn augmented_weapon(&self) -> Option<Id> {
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
    fn stats_pages(&self, session: &Session) -> usize {
        self.snapshot(session)
            .and_then(|s| extensions::WeaponView::local(s, session.catalog(), &self.game.extensions))
            .map_or(usize::from(self.native.is_some()), |view| {
                view.pages().1 + usize::from(!self.status_overview())
            })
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

    fn data<'a>(&'a self, session: &'a mut Session, catalog: &'a Catalog) -> Data<'a> {
        let mut panels = BTreeMap::new();
        let mut ids = Vec::new();
        if let Some(save) = session.saved() {
            ids.extend(save.outfit.equipped.values().copied());
            if matches!(self.view(), Box | BoxMenu) {
                ids.extend(save.instances.keys().copied());
            }
        }
        if let Some(s) = self.snapshot(session) {
            ids.extend(s.outfit.equipped.values().copied());
        }
        ids.extend(
            self.rows
                .iter()
                .skip(self.current.index / PAGE * PAGE)
                .take(PAGE)
                .filter_map(|r| r.gear),
        );
        if let Some(id) = self.selected().and_then(|r| r.gear) {
            ids.push(id);
        }
        if let Some(id) = self.box_item {
            ids.push(id);
        }
        if let Modify(id, _) | AugmentGroups(id) | Traits(id) = self.view() {
            ids.push(id);
        }
        for id in ids {
            if let alloc::collections::btree_map::Entry::Vacant(e) = panels.entry(id)
                && let Ok(p) = session.panel(id)
            {
                e.insert(p);
            }
        }
        // A tree route can be inspected even if the player lacks its source item.
        let recipe = if matches!(self.view(), Tree(_)) {
            self.tree
                .graph
                .nodes
                .get(self.current.index)
                .and_then(|node| self.tree.selected(node))
                .map(|(route, _)| route.recipe.as_str())
        } else {
            self.selected().and_then(Entry::recipe)
        };
        let cost = recipe
            .and_then(|key| catalog.recipes.get(key))
            .map(|recipe| self.game.forge_cost(recipe));
        let mut materials = BTreeMap::new();
        for price in cost
            .into_iter()
            .chain(self.preview.as_ref().map(Preview::cost))
        {
            for &id in price.materials.keys() {
                materials
                    .entry(id)
                    .or_insert_with(|| (material(id), host::stock(id)));
            }
        }
        let snapshot = self.snapshot(session);
        Data {
            balance: host::balance(),
            cost,
            materials,
            session,
            catalog,
            panels,
            snapshot,
            live: self.live.map(crate::game::status_stats),
            offhand: match &self.live {
                Some(values) => crate::game::status_element(values, 1),
                None => snapshot.and_then(|s| s.weapon.offhand.clone()),
            },
        }
    }
}
