//! 1280 × 720 design space. All panes for one candidate read the same snapshot.
use super::{rows::*, *};
use crate::{features::sharpness, game::RESISTS, menu::widgets::*};
use alloc::{collections::BTreeMap, sync::Arc};
use equipment_newtype_core::weapon::offhand::Attribute;
use equipment_newtype_core::{
    content::{Cost, Equipment as Definition, Panel, Recipe},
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
pub(super) mod box_page;
mod branches;
mod controls;
pub(super) mod decorations;
mod details;
mod hunting;
mod list;
mod pages;
pub(super) mod peer;
mod status;
mod weapon;
mod workshop_page;

const LEFT_BOX: Rect = Rect(24, 74, 318, 570);
const CENTER: Rect = Rect(354, 74, 585, 570);
const DETAIL: Rect = Rect(658, 74, 281, 570);
const SKILLS: Rect = Rect(952, 74, 304, 570);
const CELL: i32 = 80;

#[derive(Clone, Copy)]
enum List<'a> {
    Main,
    Secondary,
    Context(&'a [Entry], usize),
}

struct Data<'a> {
    session: &'a Session,
    catalog: &'a Catalog,
    panels: BTreeMap<Id, Arc<Panel>>,
    snapshot: Option<&'a Snapshot>,
    live: Option<Stats>,
    offhand: Option<Attribute>,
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
    fn jewel(&self, id: &str) -> Option<&Decoration> {
        self.catalog.decorations.get(id)
    }
}
fn production<'a>(row: &Entry, catalog: &'a Catalog) -> Option<&'a Recipe> {
    let Intent::Commit(Command::Forge {
        recipe,
        target: None,
    }) = &row.intent
    else {
        return None;
    };
    catalog.recipes.get(recipe)
}

fn craft<'a>(row: &Entry, catalog: &'a Catalog) -> Option<(&'a Recipe, &'a str, &'a Definition)> {
    let offer = production(row, catalog)?;
    let Product::Craft { equipment } = &offer.product else {
        return None;
    };
    Some((offer, equipment, catalog.equipment.get(equipment)?))
}

fn ownership_legend(c: &mut Canvas, Rect(x, y, w, _): Rect, show_forge: bool) {
    if show_forge {
        icons::forge_hammer(c, x + w - 232, y + 18, 17, true);
        c.label(Rect(x + w - 210, y + 9, 52, 35), 16, PALE, Left, "直产");
    }
    marker(c, x + w - 147, y + 27, MINT);
    c.label(Rect(x + w - 135, y + 9, 52, 35), 16, PALE, Left, "持有");
    icons::status_badge(c, x + w - 72, y + 27, true);
    c.label(Rect(x + w - 58, y + 9, 52, 35), 16, PALE, Left, "装备");
}

// Rank pips belong to the selected item. Only active series effects use
// the fitted outfit's rank when explaining what the skill will do.
fn smithy_skills(
    c: &mut Canvas,
    d: &Data,
    stats: &Stats,
    previous: Option<&Stats>,
    area: Rect,
) -> i32 {
    let Rect(x, mut y, w, h) = area;
    let bottom = y + h;
    let skills = stats.iter().filter_map(|(stat, &n)| match stat {
        Stat::Skill(id) if n > 0 => Some((id, stat, n)),
        _ => None,
    });
    let count = skills.clone().count() as i32;
    if count == 0 {
        return y;
    }
    // Allow two description lines per skill. Never use the next skill's
    // name or rank space for a partial description.
    let (title, row, line, font) = if h >= 42 + count * (29 + 2 * 23) {
        (42, 29, 23, 17)
    } else {
        (30, 24, 18, 16)
    };
    heading(c, x, y + title - 30, w, "装备技能");
    y += title;
    for (i, (id, stat, n)) in skills.enumerate() {
        if y + row > bottom {
            break;
        }
        let value = match previous.and_then(|s| s.get(stat)) {
            Some(old) if *old != n => format!("{old} → {n}"),
            _ => format!("+{n}"),
        };
        let old_lv = previous
            .and_then(|s| s.get(stat))
            .copied()
            .unwrap_or(n)
            .max(0) as u16;
        let cur_lv = n.max(0) as u16;
        let max_lv = skills::skill_max_level(d.catalog, id, cur_lv.max(old_lv));
        c.label(
            Rect(x, y, w - 178, row),
            18,
            WHITE,
            Left,
            skill_name(d.catalog, id),
        );
        skill_pips(
            c,
            x + w - 174,
            y + (row - 9) / 2,
            106,
            cur_lv,
            old_lv,
            max_lv,
        );
        c.label(Rect(x + w - 66, y, 66, row), 18, MINT, Right, &value);
        y += row;
        let space = bottom - y - (count - i as i32 - 1) * row;
        if space >= line
            && let Some(reward) = d
                .catalog
                .skills
                .get(id)
                .and_then(|s| s.levels.get(&(n as u16)))
        {
            let fitted = d.snapshot.and_then(|s| {
                crate::series::skill_description(d.catalog, &s.counts, id, s.level(id))
            });
            let lines = Canvas::lines(fitted.as_deref().unwrap_or(&reward.description), w, font);
            if lines.len() as i32 * line <= space {
                for text in lines {
                    c.label(Rect(x, y, w, line), font, PALE, Left, text);
                    y += line;
                }
            }
        }
    }
    y
}

/// MHW Research Commission obsidian-glass panel with four symmetrical
/// antique-brass filigree corner brackets.
fn panel(c: &mut Canvas, r: Rect) {
    let Rect(x, y, w, h) = r;
    c.fill(Rect(x - 3, y - 3, w + 6, h + 6), 0x78050403);
    c.fill(Rect(x - 1, y - 1, w + 2, h + 2), 0xd0090806);
    c.gradient(r, 0xf2141310, 0xec1f1c16);
    c.fill(Rect(x + 4, y + 2, w - 8, 1), 0x3effeab8);
    c.fill(Rect(x + 4, y + h - 3, w - 8, 2), 0x44070604);
    c.border(r, 0xff8c7548, 1.4);
    c.border(Rect(x + 3, y + 3, w - 6, h - 6), 0x62443824, 1.);
    let len = 14.0_f32.min((w.min(h) / 4) as f32);
    for (cx, cy, sx, sy) in [
        (x + 4, y + 4, 1.0_f32, 1.0_f32),
        (x + w - 4, y + 4, -1.0, 1.0),
        (x + 4, y + h - 4, 1.0, -1.0),
        (x + w - 4, y + h - 4, -1.0, -1.0),
    ] {
        let (fx, fy) = (cx as f32, cy as f32);
        c.path(
            &[
                [fx + sx * len, fy],
                [fx, fy],
                [fx, fy + sy * len],
            ],
            0xffc8ae70,
            1.4,
            false,
        );
        let (dx, dy) = (fx + sx * 4.5, fy + sy * 4.5);
        c.path(
            &[
                [dx, dy - 2.2],
                [dx + 2.2, dy],
                [dx, dy + 2.2],
                [dx - 2.2, dy],
            ],
            0xc8d9be7e,
            0.,
            true,
        );
    }
}

/// MHW luminous olive-gold selection bar with left accent bar and glowing inset diamond.
fn active(c: &mut Canvas, Rect(x, y, w, h): Rect) {
    c.gradient(Rect(x, y, w, h), 0xee696b29, 0xaa2e2f16);
    c.fill(Rect(x, y, 3, h), LIME);
    c.fill(Rect(x + 3, y + 1, w - 4, 2), 0x28ffffd4);
    c.fill(Rect(x, y, w, 2), 0xd8f0e682);
    c.fill(Rect(x, y + h - 2, w, 2), 0x98d8cc68);
    for (r, tint) in [(8.0_f32, 0x38787c2b), (5.0, 0x90c8e44c), (2.5, 0xffffffbf)] {
        let (px, py) = ((x + 6) as f32, (y + h / 2) as f32);
        c.path(
            &[[px, py - r], [px + r, py], [px, py + r], [px - r, py]],
            tint,
            0.,
            true,
        );
    }
}

const PAGE_KEYS: u32 = LEFT | RIGHT;

fn key_target(c: &mut Canvas, r: Rect, key: u32) {
    if key == PAGE_KEYS {
        let Rect(x, y, w, h) = r;
        c.hits.add(Rect(x, y, w / 2, h), Target::Button(LEFT));
        c.hits
            .add(Rect(x + w / 2, y, w - w / 2, h), Target::Button(RIGHT));
    } else {
        c.hits.add(r, Target::Button(key));
    }
}
fn keycap(c: &mut Canvas, x: i32, y: i32, key: u32) {
    draw_key(c, x, y, key, false);
    key_target(c, Rect(x - 4, y - 5, 40, 37), key);
}
fn draw_key(c: &mut Canvas, x: i32, y: i32, key: u32, focused: bool) {
    let (label, tint, face) = match key {
        A => ("A", 0xffc6f082, true),
        B => ("B", RED, true),
        X => ("X", 0xff9bd8ff, true),
        Y => ("Y", 0xffffdc78, true),
        L => ("L", PALE, false),
        R => ("R", PALE, false),
        ZL => ("ZL", PALE, false),
        ZR => ("ZR", PALE, false),
        LEFT => ("←", PALE, false),
        RIGHT => ("→", PALE, false),
        PAGE_KEYS => ("←→", PALE, false),
        _ => return,
    };
    let r = Rect(x, y, 32, 27);
    let tint = if focused { LIME } else { tint };
    if face {
        let (cx, cy, rx, ry) = ((x + 16) as f32, (y + 13) as f32, 13.0_f32, 13.0_f32);
        let (dx, dy) = (rx * 0.44, ry * 0.44);
        let ring = [
            [cx - dx, cy - ry],
            [cx + dx, cy - ry],
            [cx + rx, cy - dy],
            [cx + rx, cy + dy],
            [cx + dx, cy + ry],
            [cx - dx, cy + ry],
            [cx - rx, cy + dy],
            [cx - rx, cy - dy],
        ];
        c.path(&ring, 0xf611100c, 0., true);
        c.path(&ring, tint, 1.5, true);
        c.label(r, 16, tint, Center, label);
    } else {
        let (x0, y0, x1, y1) = (x as f32, y as f32, (x + 32) as f32, (y + 27) as f32);
        let chamfer = if matches!(key, L | R | ZL | ZR) { 5.0 } else { 3.0 };
        let cap = [
            [x0 + chamfer, y0],
            [x1 - chamfer, y0],
            [x1, y0 + chamfer],
            [x1, y1 - 2.],
            [x1 - 2., y1],
            [x0 + 2., y1],
            [x0, y1 - 2.],
            [x0, y0 + chamfer],
        ];
        c.path(&cap, if focused { 0xf446451e } else { 0xf416140f }, 0., true);
        c.path(&cap, tint, if focused { 1.5 } else { 1.15 }, true);
        c.label(r, if matches!(key, PAGE_KEYS) { 15 } else { 16 }, tint, Center, label);
    }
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
        c.fill(Rect(0, 0, 1280, 720), 0x420a0907);
    }
    c.gradient(Rect(0, 0, 1280, 60), 0xf60e0d0a, 0xf2171510);
    c.gradient(Rect(0, 662, 1280, 58), 0xf60e0d0a, 0xf2171510);
    c.gradient(Rect(20, 58, 1240, 1), 0x98c2a666, 0x60a08850);
    c.fill(Rect(20, 59, 1240, 1), 0x28ffe8ad);
    c.gradient(Rect(20, 662, 1240, 1), 0x98c2a666, 0x60a08850);
    c.fill(Rect(20, 663, 1240, 1), 0x22ffe8ad);
}
pub(in crate::menu) fn warning_frame(title: &str, message: &str) -> Canvas {
    let mut c = Canvas::default();
    divider(&mut c, true);
    Panels::dialog(&mut c, title, message, None);
    keycap(&mut c, 26, 677, B);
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
        let classic = session.active() == Ruleset::Classic;
        let badge_r = Rect(24, 12, 128, 34);
        c.gradient(
            badge_r,
            if classic { 0x80382e18 } else { 0x801a322c },
            0x4014120e,
        );
        c.border(
            badge_r,
            if classic { 0x90d9b870 } else { 0x906ed6bc },
            1.,
        );
        marker(c, 40, 29, if classic { GOLD } else { MINT });
        c.label(
            Rect(50, 11, 98, 36),
            20,
            if classic { GOLD } else { MINT },
            Left,
            if classic { "Classic" } else { "Newtype" },
        );
        if self.can_tab() {
            keycap(c, 166, 16, L);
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
        let mut first_tab = true;
        for (i, &(page, title)) in TABS.iter().enumerate() {
            if !self.show_tab(i) {
                continue;
            }
            let active = self.tab == Some(i);
            let r = Rect(x, 0, w, 57);
            if self.can_tab() {
                c.hits.add(r, Target::Tab(i));
            }
            if !first_tab && !active {
                c.fill(Rect(x, 15, 1, 28), 0x429c8858);
            }
            first_tab = false;
            if active {
                c.gradient(r, 0xc8646126, 0xee2e2c15);
                c.fill(Rect(x + 2, 1, w - 4, 2), 0x70f5ffa0);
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
            keycap(c, x + 8, 16, R);
        }
        let cash = format!("{} z", host::balance());
        let cash_w = (cash.chars().count() as i32 * 11).clamp(64, 136);
        zenny_coin(c, 1256 - cash_w - 14, 29, 9);
        c.label(Rect(1256 - cash_w, 7, cash_w, 43), 19, GOLD, Right, &cash);
    }
    fn price(&self, c: &mut Canvas, x: i32, top: i32, w: i32, cost: &Cost) {
        let mut y = top;
        if !cost.materials.is_empty() {
            heading(c, x, y, w, "所需素材");
            y += 33;
        }
        for (&id, &n) in &cost.materials {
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
        field(
            c,
            Rect(x, y, w, 33),
            "费用",
            &format!("{} z", cost.money),
            if cost.money > host::balance() {
                RED
            } else {
                GOLD
            },
        );
        if let Some(err) = &self.problem {
            c.label(Rect(x, y + 36, w, 34), 17, RED, Left, err);
        } else if let Some(p) = &self.preview {
            c.label(Rect(x, y + 36, w, 34), 17, GOLD, Left, &adjustment_text(p));
        }
    }

    fn row_tint(&self) -> Color {
        if self.current.on_right { GOLD } else { LIME }
    }

    fn row_highlight(&self, c: &mut Canvas, r: Rect) {
        if self.current.on_right {
            c.gradient(r, 0x72584c26, 0x30292312);
            c.fill(Rect(r.0, r.1, 3, r.3), GOLD);
            c.fill(Rect(r.0, r.1, r.2, 1), 0x48eccb8d);
            c.fill(Rect(r.0, r.1 + r.3 - 1, r.2, 1), 0x34eccb8d);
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
        let snapshot = self.snapshot(session);
        let data = Data {
            session,
            catalog,
            panels,
            snapshot,
            live: self.live.map(crate::game::status_stats),
            offhand: match &self.live {
                Some(values) => crate::game::status_element(values, 1),
                None => snapshot.and_then(|s| s.weapon.offhand.clone()),
            },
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
                "请先取消出发准备",
            );
        } else if self.stats {
            self.abilities(&mut c, &data);
        } else {
            match self.view() {
                Equipment | Actions | Slots | Jewels | Replace | Status => {
                    self.equipment(&mut c, &data);
                    self.skills(&mut c, &data);
                }
                Box | BoxMenu => self.equipment_box(&mut c, &data),
                Sets | SetMenu | Record => {
                    self.presets(&mut c, &data);
                    self.skills(&mut c, &data);
                }
                Armor | Fitting | ArmorSets | ArmorPresets | ArmorMenu(_) | WeaponLook => {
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
        if let Some(editor) = &self.editor {
            Self::name_dialog(&mut c, editor.text());
            return c;
        }
        if let Some(s) = &self.notice {
            Self::dialog(&mut c, "操作未完成", s, None);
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
            if let Some(p) = self
                .preview
                .as_ref()
                .filter(|p| p.cost().money > 0 || !p.cost().materials.is_empty())
            {
                Self::trade_dialog(&mut c, s, p, self.cancel_selected());
            } else {
                let (title, note) = s.split_once('\n').unwrap_or((s.as_str(), ""));
                let details = self
                    .preview
                    .as_ref()
                    .map_or_else(String::new, confirmation_text);
                let text = match (note.is_empty(), details.is_empty()) {
                    (true, _) => details,
                    (false, true) => note.into(),
                    (false, false) => format!("{note}\n{details}"),
                };
                Self::dialog(
                    &mut c,
                    title,
                    &text,
                    Some((self.cancel_selected(), ["确认", "取消"])),
                );
            }
        }
        self.footer(&mut c, session);
        c
    }

    fn name_dialog(c: &mut Canvas, text: &str) {
        c.hits.modal();
        c.fill(Rect(0, 0, 1280, 720), 0xa6070604);
        let modal = Rect(354, 236, 572, 244);
        panel(c, modal);
        c.gradient(Rect(360, 242, 560, 44), 0x5c46361b, 0x1814110b);
        c.label(Rect(386, 246, 508, 38), 23, GOLD, Center, "组合名称");
        rule(c, 382, 290, 516);
        well(c, Rect(384, 306, 512, 64));
        c.border(Rect(384, 306, 512, 64), 0x90c8ae70, 1.2);
        c.label(
            Rect(402, 306, 384, 64),
            24,
            WHITE,
            Left,
            &format!("{text}▏"),
        );
        let used = text.encode_utf16().count();
        c.label(
            Rect(790, 306, 88, 64),
            18,
            if used > usize::from(NAME_LIMIT) {
                RED
            } else {
                MINT
            },
            Right,
            &format!("{used} / {NAME_LIMIT}"),
        );
        for (x, key, label) in [(384, A, "确认"), (652, B, "取消")] {
            let r = Rect(x, 396, 244, 50);
            c.hits.add(r, Target::Button(key));
            if key == A {
                active(c, r);
            } else {
                well(c, r);
            }
            draw_key(c, x + 22, 407, key, false);
            c.label(
                Rect(x + 40, 396, 184, 50),
                20,
                if key == A { LIME } else { WHITE },
                Center,
                label,
            );
        }
    }

    fn trade_dialog(c: &mut Canvas, title: &str, request: &Preview, cancel: bool) {
        c.hits.modal();
        c.fill(Rect(0, 60, 1280, 602), 0xa4070604);
        let cost = request.cost();
        let note = adjustment_text(request);
        let mat_rows = cost.materials.len().min(5) as i32;
        let has_money = cost.money > 0;
        let body_h = 16
            + mat_rows * 30
            + if has_money { 34 } else { 0 }
            + if note.is_empty() { 0 } else { 32 };
        let h = (146 + body_h).clamp(226, 460);
        let y = (720 - h) / 2;
        let box_r = Rect(346, y, 588, h);
        panel(c, box_r);
        c.gradient(Rect(352, y + 6, 576, 46), 0x5c46361b, 0x1814110b);
        c.label(Rect(370, y + 12, 540, 38), 22, GOLD, Center, title);
        rule(c, 370, y + 58, 540);
        let well_r = Rect(374, y + 68, 540, body_h);
        well(c, well_r);
        let mut ly = y + 76;
        for (&id, &n) in cost.materials.iter().take(5) {
            let have = host::stock(id);
            field(
                c,
                Rect(392, ly, 504, 29),
                &material(id),
                &format!("{have} / {n}"),
                if have < n { RED } else { WHITE },
            );
            ly += 30;
        }
        if has_money {
            let bal = host::balance();
            field(
                c,
                Rect(392, ly, 504, 32),
                "费用",
                &format!("{} z", cost.money),
                if cost.money > bal { RED } else { GOLD },
            );
            ly += 34;
        }
        if !note.is_empty() {
            c.label(Rect(392, ly, 504, 28), 17, MINT, Center, &note);
        }
        let btn_y = y + h - 66;
        for (i, (key, s)) in [(A, "确认"), (B, "取消")].into_iter().enumerate() {
            let r = Rect(394 + i as i32 * 260, btn_y, 232, 48);
            c.hits.add(r, Target::Choice(i != 0));
            let focus = (i != 0) == cancel;
            if focus {
                active(c, r);
            } else {
                well(c, r);
            }
            draw_key(c, r.0 + 22, btn_y + 10, key, false);
            c.label(
                Rect(r.0 + 36, btn_y, 176, 48),
                21,
                if focus { LIME } else { WHITE },
                Center,
                s,
            );
        }
    }

    fn dialog(c: &mut Canvas, title: &str, message: &str, choices: Option<(bool, [&str; 2])>) {
        c.hits.modal();
        c.fill(Rect(0, 60, 1280, 602), 0xa4070604);
        panel(c, Rect(366, 240, 548, 230));
        c.gradient(Rect(372, 246, 536, 46), 0x5c46361b, 0x1814110b);
        c.label(Rect(391, 252, 498, 38), 22, GOLD, Center, title);
        rule(c, 389, 300, 502);
        well(c, Rect(390, 312, 500, 70));
        let lines = message.lines();
        let height = if lines.clone().count() > 1 { 28 } else { 58 };
        for (i, text) in lines.take(2).enumerate() {
            c.label(
                Rect(402, 318 + height * i as i32, 476, height),
                19,
                WHITE,
                Center,
                text,
            );
        }
        if let Some((cancel, labels)) = choices {
            for (i, (key, s)) in [(A, labels[0]), (B, labels[1])].into_iter().enumerate() {
                let r = Rect(406 + i as i32 * 247, 398, 221, 49);
                c.hits.add(r, Target::Choice(i != 0));
                let focus = (i != 0) == cancel;
                if focus {
                    active(c, r);
                } else {
                    well(c, r);
                }
                draw_key(c, r.0 + 18, 409, key, false);
                c.label(
                    Rect(r.0 + 34, 398, 168, 49),
                    21,
                    if focus { LIME } else { WHITE },
                    Center,
                    s,
                );
            }
        } else {
            let r = Rect(528, 398, 224, 49);
            c.hits.add(r, Target::Button(B));
            active(c, r);
            draw_key(c, r.0 + 20, 409, B, false);
            c.label(Rect(r.0 + 34, 398, 170, 49), 21, LIME, Center, "返回");
        }
    }
}
fn adjustment_text(request: &Preview) -> String {
    let skipped = request.skipped_decorations();
    if skipped > 0 {
        return format!("孔位不符，将跳过 {skipped} 颗装饰品");
    }
    match (request.removed_tuning(), request.returned().len()) {
        (0, 0) => String::new(),
        (0, jewels) => format!("退还 {jewels} 颗装饰品"),
        (groups, 0) => format!("自动撤销 {groups} 组客制"),
        (groups, jewels) => format!("自动撤销 {groups} 组客制  退还 {jewels} 颗装饰品"),
    }
}

fn confirmation_text(request: &Preview) -> String {
    let cost = request.cost();
    let mut text = if request.proceeds() > 0 {
        format!(
            "收入 +{} z    售后余额 {} z",
            request.proceeds(),
            host::balance().saturating_add(request.proceeds())
        )
    } else if cost.money > 0 {
        format!("{} z", cost.money)
    } else {
        String::new()
    };
    for (&id, n) in &cost.materials {
        text.push_str(&format!("  {} ×{n}", material(id)));
    }
    let mut notes = Vec::new();
    let adj = adjustment_text(request);
    if !adj.is_empty() {
        notes.push(adj);
    }
    let affected = request.affected_loadouts();
    if affected > 0 {
        notes.push(format!("同步更新 {affected} 个引用组合"));
    }
    if !notes.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&notes.join("  "));
    }
    text
}
