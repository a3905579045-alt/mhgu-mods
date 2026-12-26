//! 1280 × 720 design space. All panes for one candidate read the same snapshot.
use super::{rows::*, *};
use crate::game::RESISTS;
use alloc::{collections::BTreeMap, sync::Arc};
use equipment_newtype_core::{
    content::{Equipment as Definition, Panel, Recipe},
    stat::Stats,
};
use mhgu_ui::canvas::{
    Align::{Center, Left, Right},
    Color, Rect,
};
use mhgu_ui::pointer::Target;
mod appearances;
mod armor;
mod augment;
mod branches;
mod controls;
mod decorations;
mod details;
mod hunting;
mod list;
mod pages;
mod status;
mod weapon;
mod workshop_page;

const WHITE: Color = 0xfffaf6ea;
const GOLD: Color = 0xffeccb8d;
const PALE: Color = 0xffd6cdb9;
const DIM: Color = 0xff928c7c;
const LIME: Color = 0xfff5ffa0;
const MINT: Color = 0xff91f1d8;
const RED: Color = 0xffffaf93;
const HAIR: Color = 0x80ae965a;
const LEFT_BOX: Rect = Rect(24, 74, 318, 570);
const DETAIL: Rect = Rect(658, 74, 281, 570);
const SKILLS: Rect = Rect(952, 74, 304, 570);
const CELL: i32 = 80;

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Main,
    Secondary,
    Context,
}

struct Data<'a> {
    session: &'a Session,
    catalog: &'a Catalog,
    panels: BTreeMap<Id, Arc<Panel>>,
    snapshot: Option<&'a Snapshot>,
    live: Option<Stats>,
}
impl Data<'_> {
    fn save(&self) -> Option<&Save> {
        self.session.saved()
    }
    fn panel(&self, id: Id) -> Option<&Panel> {
        self.panels.get(&id).map(Arc::as_ref)
    }
    fn equipment(&self, id: Id) -> Option<&Definition> {
        self.catalog
            .definition(self.save()?.instances.get(&id)?)
            .ok()
    }
    fn worn(&self, slot: Slot) -> Option<&Definition> {
        self.equipment(*self.save()?.outfit.equipped.get(&slot)?)
    }
    fn listed(&self, row: &Entry) -> Option<&Definition> {
        if let Some(id) = row.gear {
            return self.equipment(id);
        }
        craft(row, self.catalog).map(|(_, _, piece)| piece)
    }
    fn jewel(&self, id: &str) -> Option<&Decoration> {
        self.catalog.decorations.get(id)
    }
}
fn craft<'a>(row: &Entry, catalog: &'a Catalog) -> Option<(&'a Recipe, &'a str, &'a Definition)> {
    let Intent::Commit(Command::Forge {
        recipe,
        target: None,
    }) = &row.intent
    else {
        return None;
    };
    let offer = catalog.recipes.get(recipe)?;
    let Product::Craft { equipment } = &offer.product else {
        return None;
    };
    Some((offer, equipment, catalog.equipment.get(equipment)?))
}

fn marker(c: &mut Canvas, x: i32, y: i32, color: Color) {
    let (x, y) = (x as f32, y as f32);
    c.path(
        &[[x - 7., y], [x, y - 7.], [x + 7., y], [x, y + 7.]],
        0xff080704,
        0.,
        true,
    );
    c.path(
        &[[x - 5., y], [x, y - 5.], [x + 5., y], [x, y + 5.]],
        color,
        0.,
        true,
    );
}

fn ownership_legend(c: &mut Canvas, Rect(x, y, w, _): Rect) {
    for (right, label, color) in [(147, "持有", MINT), (75, "装备", GOLD)] {
        marker(c, x + w - right, y + 27, color);
        c.label(
            Rect(x + w - right + 11, y + 9, 54, 35),
            17,
            PALE,
            Left,
            label,
        );
    }
}

// Both the charm tree and armor grid show skills from the selected item,
// independent of the hunter's total skill ranks.
fn smithy_skills(
    c: &mut Canvas,
    d: &Data,
    stats: &Stats,
    previous: Option<&Stats>,
    area: Rect,
) -> i32 {
    let Rect(x, mut y, w, h) = area;
    let bottom = y + h;
    let mut skills = stats
        .iter()
        .filter_map(|(stat, &n)| match stat {
            Stat::Skill(id) if n > 0 => Some((id, n)),
            _ => None,
        })
        .peekable();
    if skills.peek().is_some() {
        heading(c, x, y + 9, w, "装备技能");
        y += 42;
        for (id, n) in skills {
            if y + 29 > bottom {
                break;
            }
            c.label(
                Rect(x, y, w - 70, 28),
                18,
                WHITE,
                Left,
                skill_name(d.catalog, id),
            );
            let stat = Stat::Skill(id.clone());
            let value = match previous.and_then(|s| s.get(&stat)) {
                Some(old) if *old != n => format!("{old} → {n}"),
                _ => format!("+{n}"),
            };
            c.label(Rect(x + w - 70, y, 70, 28), 18, MINT, Right, &value);
            y += 29;
            if let Some((_, reward)) = d
                .catalog
                .skills
                .get(id)
                .and_then(|s| s.levels.range(..=n as u16).next_back())
            {
                for text in Canvas::lines(&reward.description, w, 17) {
                    if y + 23 > bottom {
                        break;
                    }
                    c.label(Rect(x, y, w, 22), 17, PALE, Left, text);
                    y += 23;
                }
            }
        }
    }
    y
}

fn affordability() -> impl FnMut(&Recipe) -> bool {
    let balance = host::balance();
    let rank = host::progress();
    let mut stock = BTreeMap::new();
    move |recipe| {
        recipe.rank <= rank
            && recipe.cost.money <= balance
            && recipe
                .cost
                .materials
                .iter()
                .all(|(&id, &n)| *stock.entry(id).or_insert_with(|| host::stock(id)) >= n)
    }
}

fn panel(c: &mut Canvas, r: Rect) {
    let Rect(x, y, w, h) = r;
    c.fill(Rect(x - 3, y - 3, w + 6, h + 6), 0x85100805);
    c.gradient(r, 0xf91b170f, 0xf3272015);
    c.border(r, 0xff655332, 1.5);
    c.border(Rect(x + 3, y + 3, w - 6, h - 6), 0x68382e1e, 1.);
    for (a, b, d) in [(x + 5, y + 5, 18), (x + w - 5, y + h - 5, -18)] {
        let (a, b, d) = (a as f32, b as f32, d as f32);
        c.path(&[[a, b], [a + d, b], [a, b + d]], 0xffac955d, 1., true);
    }
}
fn rule(c: &mut Canvas, x: i32, y: i32, w: i32) {
    c.fill(Rect(x, y, w, 1), HAIR);
}
fn header(c: &mut Canvas, r: Rect, title: &str, right: &str) {
    let Rect(x, y, w, _) = r;
    let reserved = if right.is_empty() { 0 } else { 80 };
    c.label(
        Rect(x + 22, y + 8, w - 34 - reserved, 36),
        22,
        GOLD,
        Left,
        title,
    );
    c.label(Rect(x + w - 94, y + 8, 77, 36), 17, PALE, Right, right);
    rule(c, x + 15, y + 51, w - 30);
}
fn active(c: &mut Canvas, Rect(x, y, w, h): Rect) {
    c.gradient(Rect(x, y, w, h), 0xee696b29, 0xdd39391b);
    c.fill(Rect(x, y, w, 2), 0xcae5db78);
    c.fill(Rect(x, y + h - 2, w, 2), 0x9cddd16f);
    for (n, tint) in [(10, 0x306f7327), (6, 0x86c1dd48), (3, 0xffffffaf)] {
        let (x, y, r) = (x as f32, (y + h / 2) as f32, n as f32);
        c.path(
            &[[x, y - r], [x + r, y], [x, y + r], [x - r, y]],
            tint,
            0.,
            true,
        );
    }
}
fn field(c: &mut Canvas, r: Rect, key: &str, value: &str, color: Color) {
    let Rect(x, y, w, h) = r;
    c.label(Rect(x, y, w * 55 / 100, h), 19, PALE, Left, key);
    c.label(
        Rect(x + w * 55 / 100, y, w * 45 / 100, h),
        19,
        color,
        Right,
        value,
    );
    rule(c, x, y + h, w);
}
fn heading(c: &mut Canvas, x: i32, y: i32, w: i32, label: &str) {
    let (cx, cy) = ((x + 7) as f32, (y + 15) as f32);
    c.path(
        &[[cx, cy - 7.], [cx + 7., cy], [cx, cy + 7.], [cx - 7., cy]],
        GOLD,
        1.4,
        true,
    );
    c.label(Rect(x + 21, y, w - 21, 30), 18, GOLD, Left, label);
}
fn key_target(c: &mut Canvas, r: Rect, button: &str) {
    let key = match button {
        "A" => A,
        "B" => B,
        "X" => X,
        "Y" => Y,
        "L" => L,
        "R" => R,
        "ZL" => ZL,
        "ZR" => ZR,
        "←→" | "↑↓" => {
            let Rect(x, y, w, h) = r;
            let (a, b) = if button == "←→" {
                (LEFT, RIGHT)
            } else {
                (UP, DOWN)
            };
            c.hits.add(Rect(x, y, w / 2, h), Target::Button(a));
            c.hits
                .add(Rect(x + w / 2, y, w - w / 2, h), Target::Button(b));
            return;
        }
        _ => return,
    };
    c.hits.add(r, Target::Button(key));
}
fn keycap(c: &mut Canvas, x: i32, y: i32, button: &str, enabled: bool) {
    let tint = if enabled {
        match button {
            "A" => 0xffcaee88,
            "B" => RED,
            "X" => 0xff9fd9ff,
            "Y" => 0xffffdc80,
            _ => PALE,
        }
    } else {
        DIM
    };
    let r = Rect(x, y, 32, 27);
    if enabled {
        key_target(c, Rect(x - 4, y - 5, 40, 37), button);
    }
    c.fill(r, 0xf312100c);
    c.border(r, tint, 1.2);
    c.label(r, 17, tint, Center, button);
}
fn page(i: usize, len: usize) -> String {
    if len > PAGE {
        format!("< {}/{} >", i / PAGE + 1, len.div_ceil(PAGE))
    } else {
        String::new()
    }
}
fn divider(c: &mut Canvas, dim: bool) {
    if dim {
        c.fill(Rect(0, 0, 1280, 720), 0x460b0804);
    }
    c.fill(Rect(0, 0, 1280, 60), 0xf6100d09);
    c.fill(Rect(0, 662, 1280, 58), 0xf6100d09);
    rule(c, 22, 58, 1236);
    rule(c, 22, 662, 1236);
}
pub(in crate::menu) fn warning_frame(title: &str, message: &str) -> Canvas {
    let mut c = Canvas::default();
    divider(&mut c, true);
    Panels::dialog(&mut c, title, message, None);
    keycap(&mut c, 26, 677, "B", true);
    c.label(Rect(66, 673, 76, 34), 18, WHITE, Left, "返回");
    c
}

impl Panels {
    fn native_weapon(&self) -> &str {
        self.native
            .as_ref()
            .and_then(|s| {
                core::ffi::CStr::from_bytes_until_nul(&s.weapon)
                    .ok()?
                    .to_str()
                    .ok()
            })
            .filter(|name| !name.is_empty())
            .unwrap_or("Classic")
    }
    fn bar(&self, c: &mut Canvas, session: &Session) {
        c.label(
            Rect(28, 9, 126, 40),
            21,
            MINT,
            Left,
            if session.active() == Ruleset::Classic {
                "Classic"
            } else {
                "Newtype"
            },
        );
        if self.can_tab() {
            keycap(c, 166, 16, "L", true);
        }
        if self.origin == host::STATUS {
            let title = if self.equipment_details {
                "装备详情"
            } else {
                "人物状态"
            };
            c.label(Rect(210, 0, 852, 57), 22, GOLD, Center, title);
        }
        let mut x = 210;
        let visible = (0..TABS.len()).filter(|&i| self.show_tab(i)).count();
        let w = if visible > 1 {
            852 / visible as i32
        } else {
            142
        };
        for (i, &(page, title)) in TABS.iter().enumerate() {
            if !self.show_tab(i) {
                continue;
            }
            let active = self.tab == Some(i);
            let r = Rect(x, 0, w, 57);
            if self.can_tab() {
                c.hits.add(r, Target::Tab(i));
            }
            if active {
                c.gradient(r, 0xb4625d25, 0xe8333016);
                c.fill(Rect(x, 55, w, 3), LIME);
                c.path(
                    &[
                        [(x + w / 2 - 6) as f32, 58.],
                        [(x + w / 2 + 6) as f32, 58.],
                        [(x + w / 2) as f32, 63.],
                    ],
                    LIME,
                    0.,
                    true,
                );
            }
            let title = if page == Forge && self.origin == host::SHOP {
                "装备商店"
            } else {
                title
            };
            c.label(r, 20, if active { LIME } else { PALE }, Center, title);
            x += w;
        }
        if self.can_tab() {
            keycap(c, x + 8, 16, "R", true);
        }
        c.label(
            Rect(1119, 7, 137, 43),
            19,
            GOLD,
            Right,
            &format!("{} z", host::balance()),
        );
    }
    fn price(&self, c: &mut Canvas, x: i32, top: i32, w: i32, recipe: &Recipe) {
        let mut y = top;
        if !recipe.cost.materials.is_empty()
            || !matches!(self.view(), Modify(_, Operation::Augment))
        {
            heading(c, x, y, w, "所需素材");
            y += 33;
        }
        for (&id, &n) in &recipe.cost.materials {
            let have = host::stock(id);
            field(
                c,
                Rect(x, y, w, 29),
                &material(id),
                &format!("{have} / {n}"),
                if have < n { RED } else { WHITE },
            );
            y += 30;
        }
        let cost = recipe.cost.money;
        field(
            c,
            Rect(x, y, w, 33),
            "费用",
            &format!("{cost} z"),
            if cost > host::balance() { RED } else { GOLD },
        );
        if let Some(err) = &self.problem {
            c.label(Rect(x, y + 36, w, 34), 17, RED, Left, error_text(err));
        } else if let Some(p) = &self.preview
            && !p.returned().is_empty()
        {
            c.label(
                Rect(x, y + 36, w, 34),
                17,
                GOLD,
                Left,
                &format!("退还 {} 颗装饰品", p.returned().len()),
            );
        }
    }

    fn row_tint(&self) -> Color {
        if self.current.on_right { GOLD } else { LIME }
    }

    fn row_highlight(&self, c: &mut Canvas, r: Rect) {
        if self.current.on_right {
            c.fill(r, 0x665d5530);
            c.fill(Rect(r.0, r.1, 3, r.3), GOLD);
        } else {
            active(c, r);
        }
    }

    pub(in crate::menu::panels) fn paint(
        &self,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Canvas {
        let mut panels = BTreeMap::new();
        let mut ids = Vec::new();
        if let Some(save) = session.saved() {
            ids.extend(save.outfit.equipped.values().copied());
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
        if let Modify(id, _) | Traits(id) = self.view() {
            ids.push(id);
        }
        for id in ids {
            if let alloc::collections::btree_map::Entry::Vacant(e) = panels.entry(id)
                && let Ok(p) = session.panel(id)
            {
                e.insert(p);
            }
        }
        let data = Data {
            session,
            catalog,
            panels,
            snapshot: self.snapshot(session),
            live: self.live.map(crate::game::status_stats),
        };
        let mut c = Canvas::default();
        divider(&mut c, self.origin != host::STATUS);
        self.bar(&mut c, session);
        if self.limited && self.origin != host::STATUS {
            panel(&mut c, Rect(409, 282, 462, 141));
            c.label(Rect(423, 296, 434, 44), 24, GOLD, Center, "暂时无法切换");
            c.label(
                Rect(423, 353, 434, 38),
                20,
                WHITE,
                Center,
                if session.place() == Place::OnlineHub {
                    "请先退出联机"
                } else {
                    "请先取消出发准备"
                },
            );
        } else if self.stats {
            self.abilities(&mut c, &data);
        } else {
            match self.view() {
                Equipment | Actions | Slots | Jewels | Replace | Status => {
                    self.equipment(&mut c, &data);
                    self.skills(&mut c, &data);
                }
                Sets | SetMenu | Record => {
                    self.presets(&mut c, &data);
                    self.skills(&mut c, &data);
                }
                Armor | Fitting | ArmorPresets | ArmorMenu(_) | WeaponLook => {
                    self.appearances(&mut c, &data)
                }
                Stock | Sale => self.bag(&mut c, &data),
                System => self.systems(&mut c, &data),
                Help => pages::help(&mut c),
                Style | PickStyle | Arts(_) => self.hunting(&mut c, &data),
                ForgeArmor => self.armor_smithy(&mut c, &data),
                Tree(category) => self.branches(&mut c, &data, category),
                _ => self.workshop(&mut c, &data),
            }
        }
        if !self.stats && self.limited && self.origin != host::STATUS {
            c.hits.modal();
        }
        if let Some(s) = &self.notice {
            Self::dialog(&mut c, "操作未完成", error_text(s), None);
        } else if let Some(Question::Wear { item, removes_arts }) =
            self.question.as_ref().map(|q| &q.command)
        {
            let message = if *removes_arts {
                "是否立即穿戴？将卸下不兼容的狩技"
            } else {
                "是否立即穿戴？"
            };
            Self::dialog(
                &mut c,
                item,
                message,
                Some((self.cancel_selected(), ["是", "否"])),
            );
        } else if let Some(Question::Confirm(s)) = self.question.as_ref().map(|q| &q.command) {
            let mut text = String::new();
            if let Some(request) = &self.preview {
                text = cost_text(request.cost());
                if !request.returned().is_empty() {
                    text.push_str(&format!("  退还 {} 颗装饰品", request.returned().len()));
                }
            }
            Self::dialog(
                &mut c,
                s,
                &text,
                Some((self.cancel_selected(), ["确认", "取消"])),
            );
        }
        self.footer(&mut c, session);
        c
    }

    fn dialog(c: &mut Canvas, title: &str, message: &str, choices: Option<(bool, [&str; 2])>) {
        c.hits.modal();
        c.fill(Rect(0, 60, 1280, 602), 0x8e090806);
        panel(c, Rect(366, 244, 548, 222));
        c.label(Rect(391, 263, 498, 46), 24, GOLD, Center, title);
        rule(c, 389, 317, 502);
        c.label(Rect(389, 334, 502, 39), 19, WHITE, Center, message);
        if let Some((cancel, labels)) = choices {
            for (i, s) in labels.into_iter().enumerate() {
                let r = Rect(406 + i as i32 * 247, 390, 221, 49);
                c.hits.add(r, Target::Choice(i != 0));
                let focus = (i != 0) == cancel;
                if focus {
                    active(c, r);
                }
                c.label(r, 21, if focus { LIME } else { WHITE }, Center, s);
            }
        } else {
            let r = Rect(528, 390, 224, 49);
            c.hits.add(r, Target::Button(B));
            active(c, r);
            c.label(r, 21, LIME, Center, "返回");
        }
    }
}
fn cost_text(cost: &equipment_newtype_core::content::Cost) -> String {
    let mut text = if cost.money > 0 {
        format!("{} z", cost.money)
    } else {
        String::new()
    };
    for (&id, n) in &cost.materials {
        text.push_str(&format!("  {} ×{n}", material(id)));
    }
    text
}
