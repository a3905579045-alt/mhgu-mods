//! One read-only selection. GU owns the roster and the lifetime of the selected player.
use super::*;
use crate::features;
use equipment_newtype_api::panel as region;
use equipment_newtype_core::{content::Model, profile::EquipmentSnapshot, weapon::Weapon};
use extensions::WeaponView;

pub(in crate::menu::panels) struct Peer {
    member: host::PeerEquipment,
    bytes: Vec<u8>,
    snapshot: Option<EquipmentSnapshot>,
    weapon: Option<(Model, Weapon)>,
    skills: Vec<skills::SkillRow>,
    part: usize,
    page: usize,
    skill: usize,
}

impl Panels {
    pub(crate) fn close_peer(&mut self) {
        if self.peer.take().is_some() && !self.open() {
            overlay::hide();
        }
    }

    pub(crate) fn inspect(
        &mut self,
        catalog: &Catalog,
        member: &host::PeerEquipment,
        keys: u32,
        bytes: &[u8],
    ) -> bool {
        if self.open() {
            return false;
        }
        // Keep failed decodes too, until GU replaces the packet or changes focus.
        let changed = self
            .peer
            .as_ref()
            .is_none_or(|p| p.member.slot != member.slot || p.bytes != bytes);
        if changed {
            let mut snapshot = EquipmentSnapshot::decode(bytes);
            let weapon = snapshot.as_mut().and_then(|s| s.resolve_weapon(catalog));
            let skills = snapshot
                .as_ref()
                .map(|s| skills::peer_rows(catalog, s))
                .unwrap_or_default();
            self.peer = Some(Peer {
                member: *member,
                bytes: bytes.into(),
                snapshot,
                weapon,
                skills,
                part: 0,
                page: 0,
                skill: 0,
            });
        }
        let Some(peer) = &mut self.peer else {
            return false;
        };
        let Some(s) = &peer.snapshot else {
            return false;
        };
        let input = keys & (PAGE_KEYS | UP | DOWN | ZL | ZR);
        // GU can change a style, art or SP without changing the attachment.
        if !changed && peer.member == *member && input == 0 {
            overlay::touch();
            return true;
        }
        peer.member = *member;
        let view = peer.weapon.as_ref().map(|(model, weapon)| {
            let item = &s.equipment[&Slot::Weapon];
            WeaponView {
                model: *model,
                weapon,
                stats: &item.stats,
                features: &item.features,
                providers: &self.extensions,
            }
        });
        let (pages, weapon_count) = view.map_or((features::Pages::None, 0), WeaponView::pages);
        let count = 2 + weapon_count;
        if !changed && input != 0 {
            let step = if keys & (UP | LEFT | ZL) != 0 { -1 } else { 1 };
            if keys & (UP | DOWN) != 0 {
                peer.part = circle(peer.part, step, SLOTS.len());
                peer.page = 1;
            } else if keys & PAGE_KEYS != 0 {
                peer.page = circle(peer.page, step, count);
            } else {
                peer.skill = circle(peer.skill, step, peer.skills.len());
            }
        }

        let mut c = Canvas::default();
        c.fill(Rect(0, 0, 1280, 720), 0xf10b0906);
        divider(&mut c, false);
        let badge_r = Rect(24, 12, 132, 34);
        c.gradient(badge_r, 0x80382e18, 0x4014120e);
        c.border(badge_r, 0x90d9b870, 1.);
        marker(&mut c, 40, 29, GOLD);
        let title = match member.name() {
            Some(name) => format!("队友装备    {name}"),
            None => format!("队友装备    {}P", member.slot + 1),
        };
        c.label(Rect(54, 6, 1200, 48), 23, GOLD, Left, &title);
        panel(&mut c, LEFT_BOX);
        for (i, &part) in SLOTS.iter().enumerate() {
            let Rect(x, top, w, _) = LEFT_BOX;
            let y = top + 5 + i as i32 * CELL;
            let item = s.equipment.get(&part);
            let selected = i == peer.part && peer.page == 1;
            if selected {
                active(&mut c, Rect(x + 10, y, w - 20, CELL));
            } else if i % 2 == 1 {
                c.fill(Rect(x + 10, y, w - 20, CELL), ROW_ALT);
            }
            let def = item
                .and_then(|it| catalog.equipment.get(&it.equipment))
                .filter(|d| d.slot == part);
            self.icons
                .draw(&mut c, part, def, Rect(x + 24, y + 19, 42, 42), selected);
            let label = match item.and_then(|it| it.armor_level) {
                Some(n) => format!("{}  Lv.{n}", PARTS[i]),
                None => PARTS[i].into(),
            };
            let hole_list: Vec<(u16, u16)> = item
                .map(|it| {
                    it.stats
                        .iter()
                        .filter_map(|(st, &n)| match st {
                            Stat::SocketLevel(id) if n > 0 => Some((*id, n as u16)),
                            _ => None,
                        })
                        .take(3)
                        .collect()
                })
                .unwrap_or_default();
            let text_w = if hole_list.is_empty() { w - 102 } else { w - 146 };
            c.label(Rect(x + 80, y + 7, text_w, 28), 16, PALE, Left, &label);
            let name = item.map_or("—", |it| equipment_name(catalog, &it.equipment));
            c.label(
                Rect(x + 80, y + 35, text_w, 34),
                19,
                if selected { LIME } else { WHITE },
                Left,
                name,
            );
            if let Some(it) = item
                && !hole_list.is_empty()
            {
                for (j, &(hole_id, cap)) in hole_list.iter().enumerate() {
                    let sy = y + j as i32 * 25 + 15;
                    let r = Rect(x + w - 60, sy - 12, 42, 24);
                    c.fill(r, 0xd90e0c08);
                    c.border(r, 0x446c5b3b, 0.8);
                    let stone = it.sockets.get(&hole_id).and_then(|k| catalog.decorations.get(k));
                    icons::socket(&mut c, x + w - 39, sy, 30, cap, stone);
                }
            }
            rule(&mut c, x + 12, y + CELL, w - 24);
        }
        panel(&mut c, CENTER);
        let counter = format!("< {}/{} >", peer.page + 1, count);
        match peer.page {
            0 => overview(&mut c, s, view, member, &counter),
            1 => piece(&mut c, s, catalog, peer.part, view, &counter),
            page => {
                if let Some(view) = view {
                    view.draw_page(&pages, &mut c, CENTER, page - 2, &counter);
                }
            }
        }
        Self::skill_list(
            &mut c,
            &peer.skills,
            peer.skill,
            None,
            !peer.skills.is_empty(),
            None,
        );
        let mut fx = 26;
        pill(&mut c, Rect(fx, 677, 36, 27), "↑↓", PALE, 0xf416140f, PALE);
        c.label(Rect(fx + 42, 673, 84, 34), 17, WHITE, Left, "装备部位");
        fx += 140;
        draw_key(&mut c, fx, 677, PAGE_KEYS, false);
        c.label(Rect(fx + 38, 673, 84, 34), 17, WHITE, Left, "切换详情");
        fx += 136;
        if peer.skills.len() > 1 {
            draw_key(&mut c, fx, 677, ZL, false);
            draw_key(&mut c, fx + 36, 677, ZR, false);
            c.label(Rect(fx + 74, 673, 84, 34), 17, WHITE, Left, "查看技能");
            fx += 172;
        }
        for (key, hint) in [(X, "随从"), (B, "返回")] {
            draw_key(&mut c, fx, 677, key, false);
            let w = hint.chars().count() as i32 * 18;
            c.label(Rect(fx + 38, 673, w, 34), 17, WHITE, Left, hint);
            fx += w + 54;
        }
        overlay::show(c);
        true
    }
}

fn weapon_summary(c: &mut Canvas, s: &EquipmentSnapshot, view: Option<WeaponView<'_>>, r: Rect) {
    let Some(view) = view else { return };
    let Rect(x, _, w, h) = r;
    let top = sharpness::draw_edge(c, view.weapon.sharpness, s.sharpness_limit, r);
    view.summary(c, region::STATS, Rect(x, top, w, h));
}

fn overview(
    c: &mut Canvas,
    s: &EquipmentSnapshot,
    view: Option<WeaponView<'_>>,
    member: &host::PeerEquipment,
    counter: &str,
) {
    let body = status::overview_compare(
        c,
        CENTER,
        counter,
        &s.stats,
        None,
        view.and_then(|v| v.weapon.offhand.as_ref()),
        |c, r| weapon_summary(c, s, view, r),
    );
    let style = if member.kind == 0 {
        view.filter(|v| v.model.registered)
            .and_then(|v| styles::name(v.model, member.style))
            .unwrap_or_else(|| "未知风格".into())
    } else {
        styles::native_name(member.kind, member.style)
            .unwrap_or_else(|| format!("风格 #{}", member.style))
    };
    hunting::summary(c, body, &style, member.slots, &member.arts, member.sp);
}

fn piece(
    c: &mut Canvas,
    s: &EquipmentSnapshot,
    catalog: &Catalog,
    part: usize,
    view: Option<WeaponView<'_>>,
    counter: &str,
) {
    let slot = SLOTS[part];
    let Rect(x, y, w, _) = page_body(c, CENTER, PARTS[part], counter);
    let Some(item) = s.equipment.get(&slot) else {
        c.label(Rect(x, y, w, 45), 20, DIM, Center, "未装备");
        return;
    };
    c.label(
        Rect(x, y, w, 37),
        22,
        WHITE,
        Left,
        equipment_name(catalog, &item.equipment),
    );
    let mut top = y + 47;
    if let Some(look) = item
        .appearance
        .as_ref()
        .and_then(|id| catalog.equipment.get(id))
    {
        field(c, Rect(x, top, w, 34), "外观", &look.name, PALE);
        top += 44;
    }
    let col = w / 2 - 14;
    let right = x + w - col;
    if slot == Slot::Weapon {
        let offhand = view.and_then(|v| s.piece_offhand(v.weapon));
        let y = details::attack(c, &item.stats, offhand.as_ref(), Rect(x, top, col, 35));
        weapon_summary(c, s, view, Rect(x, y, col, 35));
    } else if slot.is_armor() {
        Panels::defense(c, &item.stats, x, top, col);
    }
    let mut py = top;
    for (stat, &amount) in &item.stats {
        if amount == 0 || py > 597 {
            continue;
        }
        match stat {
            Stat::Skill(id) => {
                field(
                    c,
                    Rect(right, py, col, 36),
                    skill_name(catalog, id),
                    &format!("{amount:+}"),
                    MINT,
                );
                py += 37;
            }
            Stat::SocketLevel(id) => {
                let key = item.sockets.get(id);
                let stone = key.and_then(|k| catalog.decorations.get(k));
                icons::socket(c, right + 22, py + 21, 47, amount as u16, stone);
                c.label(
                    Rect(right + 50, py, 47, 43),
                    16,
                    GOLD,
                    Left,
                    &format!("Lv.{amount}"),
                );
                c.label(
                    Rect(right + 98, py, col - 98, 43),
                    18,
                    WHITE,
                    Left,
                    key.map_or("空槽", |k| jewel_name(catalog, k)),
                );
                py += 44;
            }
            Stat::Attack | Stat::Affinity | Stat::Element(_) | Stat::Ailment(_)
                if slot == Slot::Weapon => {}
            Stat::Defense | Stat::Resistance(_) if slot.is_armor() => {}
            _ => {
                let suffix = if *stat == Stat::Affinity { "%" } else { "" };
                field(
                    c,
                    Rect(right, py, col, 36),
                    &stat_name(stat),
                    &format!("{amount:+}{suffix}"),
                    WHITE,
                );
                py += 37;
            }
        }
    }
}
