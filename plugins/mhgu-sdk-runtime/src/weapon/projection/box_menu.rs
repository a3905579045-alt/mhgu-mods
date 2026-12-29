//! A provider may append one entry to GU's six stock equipment actions.
//! A provider can own drawing or reuse GU's six labels and moving cursor.
use super::{ACTIVE, flags, global, scene_menu};
use crate::{
    gu::{gu, read, set},
    save::extension,
    weapon::inventory,
};
use core::ffi::CStr;
use mhgu_sdk::{
    equipment_session::{self as api, Page},
    sync::Shared,
};

const ROWS: [u32; 6] = [18, 19, 20, 21, 29, 30];
const STOCK: u32 = ROWS.len() as u32;
const ENTRY_TAG: u32 = u32::from_le_bytes(*b"EQSM");

#[derive(Clone, Copy)]
struct Entry {
    owner: u32,
    layout: u32,
    group: u32,
    label: [u8; 96],
}

static ENTRY: Shared<Option<Entry>> = Shared::new(None);
static SHORTCUT: Shared<Option<(u32, u32)>> = Shared::new(None);
static PAGE: Shared<Option<(u32, Page)>> = Shared::new(None);
// Only the box owns the left menu. The description and key hints belong
// to the resident UI, which can outlive (or be replaced before) this box.
struct Hidden {
    owner: u32,
    panel: u32,
    resident: u32,
    hints: [Option<(u32, u32, u32)>; 3],
}
static HIDDEN: Shared<Option<Hidden>> = Shared::new(None);

pub(super) fn install(base: u32) {
    forge::install_hook!(base, open_menu);
    forge::install_hook!(base, draw);
    forge::install_hook!(base, close_box);
}

pub(super) fn install_shortcuts(base: u32) {
    forge::install_hook!(base, open_sets);
    forge::install_hook!(base, open_style);
}

// 713DB8 stores the selected row at +112 and the child controller at +116.
// Run the equipment controller (5) instead of My Sets (6) or Style (7).
// Keep +112 so 714598 restores the cursor to the row the player chose.
unsafe fn shortcut(owner: u32, flag: u32) -> Option<u32> {
    if !super::projected() || super::local_binding().is_none() {
        return None;
    }
    unsafe {
        set(owner, 116, 5u32);
        let result = gu!(0x714b20, owner);
        SHORTCUT.with(|s| *s = Some((owner, flag)));
        Some(result)
    }
}

#[forge::hook(offset = 0x714be4)]
unsafe fn open_sets(owner: u32) -> u32 {
    unsafe { shortcut(owner, api::EQUIPMENT_SETS) }.unwrap_or_else(|| original!(owner))
}

#[forge::hook(offset = 0x714d00)]
unsafe fn open_style(owner: u32) -> u32 {
    unsafe { shortcut(owner, api::STYLE_AND_ARTS) }.unwrap_or_else(|| original!(owner))
}

pub(super) fn reset() {
    SHORTCUT.with(|s| *s = None);
    if let Some((owner, _)) = PAGE.with(Option::take)
        && let Some(listener) = extension::listener()
    {
        scene_menu::close_viewer(owner, api::ROOT);
        let mut page = Page::EMPTY;
        unsafe { (listener.menu)(api::CLOSED, 0, 0, &mut page) };
    }
    ENTRY.with(|e| *e = None);
    // The owner may no longer exist. Only restore still-live resident groups.
    if let Some(hidden) = HIDDEN.with(Option::take) {
        hidden.restore_hints();
    }
}

// uUIItemBox vtable 177DC28 + 40. On forced teardown, return the preview
// actor before GU releases its panels and wakes the controller below.
#[forge::hook(offset = 0x713cc4)]
unsafe fn close_box(owner: u32, arg1: u32, arg2: u32) -> u32 {
    if PAGE.with(|p| p.as_ref().is_some_and(|p| p.0 == owner))
        || ENTRY.with(|e| e.is_some_and(|e| e.owner == owner))
    {
        reset();
    }
    original!(owner, arg1, arg2)
}

fn resident() -> u32 {
    let ui = global(0x1899458);
    if ui == 0 {
        0
    } else {
        unsafe { gu!(0x55d2b4, ui, 0) }
    }
}

fn widget(owner: u32, slot: u32) -> u32 {
    unsafe {
        if owner == 0 || read::<u32>(owner, 48) <= slot || read::<u32>(owner, 52) == 0 {
            return 0;
        }
        gu!(0x65cb3c, owner, slot)
    }
}

// 65E5BC supplies the description (resident 4), 718A0C the key guide
// (resident 5). 64297C and 6436EC bind one and two root groups respectively.
const HINTS: [(u32, u32); 3] = [(4, 0), (5, 0), (5, 1)];

fn hint_group(resident: u32, slot: u32, index: u32) -> Option<(u32, u32, u32)> {
    let panel = widget(resident, slot);
    unsafe {
        if panel == 0 || read::<u32>(panel, 68) <= index {
            return None;
        }
        let layout = read::<u32>(panel, 36);
        let group = read::<u32>(panel, 40 + index * 4);
        (layout != 0 && group < read::<u32>(layout, 664)).then_some((panel, layout, group))
    }
}

impl Hidden {
    fn restore_hints(&self) {
        let current = resident();
        if current == 0 || current != self.resident {
            return;
        }
        for ((slot, index), old) in HINTS.into_iter().zip(self.hints) {
            if let Some((panel, layout, group)) = hint_group(current, slot, index)
                && Some((panel, layout, group)) == old
                && unsafe { read::<u8>(panel, 24) } != 0
            {
                unsafe {
                    gu!(0x54533c, layout, group, 1);
                }
            }
        }
    }
}

fn stock_panel(owner: u32, show: bool) {
    let panel = widget(owner, 0);
    if show {
        if let Some(hidden) = HIDDEN.with(|h| h.take_if(|id| id.owner == owner)) {
            if panel != 0 && hidden.panel == panel {
                unsafe {
                    gu!(0x65cba0, owner, 0);
                }
            }
            hidden.restore_hints();
        }
    } else if panel != 0 && unsafe { read::<u8>(panel, 24) } != 0 {
        // Match 718084 and 720F28. Null_main (0) and Null_sub (15) are
        // siblings in menu_left.gui. Only the recursive event reaches both.
        unsafe {
            gu!(0x65cbc4, owner, 0);
        }
        let resident = resident();
        let hints = HINTS.map(|(slot, index)| {
            let (panel, layout, group) = hint_group(resident, slot, index)?;
            unsafe {
                if read::<u8>(panel, 24) == 0 || gu!(0x545380, layout, group) == 0 {
                    return None;
                }
                gu!(0x54533c, layout, group, 0);
            }
            Some((panel, layout, group))
        });
        HIDDEN.with(|h| {
            *h = Some(Hidden {
                owner,
                panel,
                resident,
                hints,
            })
        });
    }
}

// 5C1CE0 builds the submenu from menu_left.gui. Its six row IDs and five
// separators are fixed-size arrays. Use GU's own dynamic group list instead
// of indexing a seventh element, and let the layout own and release it.
unsafe fn entry_group(layout: u32) -> Option<u32> {
    unsafe {
        if layout == 0 || read::<u32>(layout, 664) <= 30 {
            return None;
        }
        let last = gu!(0x544fe8, layout, 30);
        let previous = gu!(0x544fe8, layout, 29);
        if last == 0 || previous == 0 || gu!(0x544fe8, layout, 17) == 0 {
            return None;
        }
        // Reuse the same tagged child on reentry, as in 57A620. Null_mesS
        // (17) is the parent of Anm_mesS_00..05. The last pair fixes spacing.
        let mut group = gu!(0x548204, layout, ENTRY_TAG, 1, 0);
        if group == u32::MAX {
            group = gu!(
                0x5451c4,
                layout,
                read(last, 208),
                read(last, 212),
                17,
                ENTRY_TAG,
                1
            );
            if group == u32::MAX {
                return None;
            }
        }
        let node = gu!(0x544fe8, layout, group);
        if node == 0 {
            return None;
        }
        gu!(0x54533c, layout, group, 0);
        let parts = read::<u32>(node, 216);
        if parts == 0 || read::<u32>(parts, 4) == 0 {
            return None;
        }
        let mut pos: [f32; 2] = read(last, 144);
        pos[1] += pos[1] - read::<f32>(previous, 148);
        gu!(0x545bcc, layout, group, pos.as_ptr() as u32);
        Some(group)
    }
}

#[forge::hook(offset = 0x714b20)]
unsafe fn open_menu(owner: u32) -> u32 {
    let result = original!(owner);
    reset();
    let Some(listener) = extension::listener() else {
        return result;
    };
    if inventory::hunter_equipment().is_none() {
        return result;
    }
    let mut page = Page::EMPTY;
    if unsafe { (listener.menu)(api::ENTRY, 0, flags(), &mut page) } != api::DISPLAY
        || page.count != 1
        || page.labels[0][0] == 0
        || CStr::from_bytes_until_nul(&page.labels[0]).is_err()
    {
        return result;
    }
    unsafe {
        let panel = gu!(0x65cb3c, owner, 0);
        if panel == 0 || read::<u32>(panel, 180) == 0 {
            return result;
        }
        let layout = read(panel, 36);
        if let Some(group) = entry_group(layout) {
            ENTRY.with(|e| {
                *e = Some(Entry {
                    owner,
                    layout,
                    group,
                    label: page.labels[0],
                })
            });
            gu!(0x54edec, owner + 336, STOCK + 1, 1, 0);
        }
    }
    result
}

impl Entry {
    unsafe fn set_visible(&self, sub: u32, show: bool) {
        // 5C5500 scales the window for the requested height, and iterates
        // only its own six widgets. 5C56E8 positions the cursor by stride.
        let count = STOCK + u32::from(show);
        unsafe {
            if read::<u32>(sub, 100) != count {
                gu!(0x5c5500, sub, count);
                gu!(0x54533c, self.layout, self.group, u32::from(show));
            }
        }
    }
}

fn leave_menu(owner: u32) {
    let Some(entry) = ENTRY.with(|e| e.take_if(|e| e.owner == owner)) else {
        return;
    };
    unsafe {
        let panel = gu!(0x65cb3c, owner, 0);
        if panel != 0 && read::<u32>(panel, 36) == entry.layout {
            let sub = read::<u32>(panel, 180);
            if sub != 0 {
                entry.set_visible(sub, false);
            }
        }
        gu!(0x54edec, owner + 336, STOCK, 1, 1);
        set(owner, 132, u32::from(read::<u8>(owner + 336, 13)));
    }
}

pub(crate) fn input(owner: u32, state: u32, back: &mut bool) -> bool {
    let Some(listener) = extension::listener() else {
        return false;
    };
    let current_page = PAGE.with(|p| {
        p.as_ref()
            .filter(|(current, _)| *current == owner)
            .map(|(_, page)| page.count)
    });
    let opened = current_page.is_some();
    if state != 1 || inventory::hunter_equipment().is_none() {
        if opened {
            scene_menu::close_viewer(owner, api::ROOT);
            stock_panel(owner, true);
            PAGE.with(|p| *p = None);
            let mut page = Page::EMPTY;
            unsafe { (listener.menu)(api::CLOSED, 0, 0, &mut page) };
        }
        return false;
    }
    let Some(pressed) = scene_menu::buttons() else {
        return false;
    };
    let current = unsafe { read::<u32>(owner, 132) };
    let confirm_entry = !opened
        && current == STOCK
        && pressed & 0x2000 != 0
        && ENTRY.with(|e| e.is_some_and(|e| e.owner == owner));
    let event = if opened {
        api::INPUT
    } else if confirm_entry || (pressed & 0x1000 != 0 && ACTIVE.with(|a| a.is_none())) {
        api::OPEN
    } else {
        api::ROOT
    };
    if event == api::ROOT && ACTIVE.with(|a| a.is_none()) {
        if pressed & 0x4000 != 0 {
            leave_menu(owner);
        }
        return false;
    }
    if current_page.is_some_and(|count| count != 0) && pressed == 0 {
        return true;
    }
    let input = if opened { pressed } else { 0 };
    let mut page = Page::EMPTY;
    let shortcut = SHORTCUT.with(|s| s.take_if(|(id, _)| *id == owner));
    let mut context = flags();
    if event == api::ROOT
        && let Some((_, flag)) = shortcut
    {
        context |= flag;
    }
    let reply = unsafe { (listener.menu)(event, input, context, &mut page) };
    super::commit();
    if reply == api::OVERLAY {
        // The provider owns drawing and focus. Leave GU's original six rows
        // and current index alone, including on idle frames.
        if current_page != Some(0) {
            PAGE.with(|p| *p = Some((owner, Page::EMPTY)));
            stock_panel(owner, false);
        }
        if ACTIVE.with(|a| a.is_some()) {
            scene_menu::frame(owner, api::ROOT);
        }
        return true;
    }
    if current_page == Some(0) {
        stock_panel(owner, true);
        scene_menu::close_viewer(owner, api::ROOT);
    }
    if reply == api::DISPLAY && (1..=STOCK).contains(&page.count) && page.selected < page.count {
        let panel = unsafe { gu!(0x65cb3c, owner, 0) };
        if panel != 0 {
            // GU animates its cursor from +13. Keep +132 as the stock selection
            // so closing a custom page can restore the exact row it came from.
            unsafe { set(owner + 336, 13, page.selected as u8) };
            PAGE.with(|p| *p = Some((owner, page)));
            return true;
        }
    }
    PAGE.with(|p| *p = None);
    if opened {
        unsafe { set(owner + 336, 13, current as u8) };
    }
    *back = opened && reply == api::BACK;
    if *back || reply == api::PASS && pressed & 0x4000 != 0 {
        leave_menu(owner);
    }
    // GU's confirm dispatcher has cases 0..5 only. Never dispatch the new row.
    reply == api::DISMISS || confirm_entry
}

// GU's normal and selected colours (0 and 1) are both nearly white.
// Use the bright yellow swatch (4) and a marker independent of text colour.
unsafe fn row(panel: u32, group: u32, text: &[u8; 96], selected: bool) {
    if CStr::from_bytes_until_nul(text).is_err() {
        return;
    }
    let mut marked = [0u8; 98];
    let label = if selected {
        marked[..2].copy_from_slice(b"> ");
        marked[2..].copy_from_slice(text);
        marked.as_ptr()
    } else {
        text.as_ptr()
    };
    unsafe {
        gu!(0x56ea08, panel, group, 1, label as u32);
        let color = gu!(0x550354, 1, 0, u32::from(selected), 1);
        gu!(0x56e6fc, panel, group, 1, color);
    }
}

#[forge::hook(offset = 0x5c2034)]
unsafe fn draw(panel: u32) -> u32 {
    let out = original!(panel);
    if panel == 0
        || unsafe { read::<u32>(panel, 156) } != 3
        || inventory::hunter_equipment().is_none()
    {
        return out;
    }
    let sub = unsafe { read::<u32>(panel, 180) };
    if sub == 0 {
        return out;
    }
    // Match 5C2034. This is the nested cursor, not the parent at panel+84.
    let cursor = unsafe {
        let table = read::<u32>(sub, 0);
        if table == 0 {
            return out;
        }
        let get: unsafe extern "C" fn(u32) -> u32 = core::mem::transmute(read::<u32>(table, 100));
        get(sub)
    };
    let page = PAGE.with(|p| *p).filter(|(owner, _)| cursor == owner + 336);
    if let Some(entry) = ENTRY
        .with(|e| *e)
        .filter(|e| cursor == e.owner + 336 && unsafe { read::<u32>(panel, 36) } == e.layout)
    {
        unsafe {
            let visible = page.is_none() && read::<u32>(entry.owner, 88) == 1;
            entry.set_visible(sub, visible);
            if visible {
                let index = read::<u8>(cursor, 13) as usize;
                row(panel, entry.group, &entry.label, index == ROWS.len());
                if let Some(&group) = ROWS.get(index)
                    && read::<u8>(panel, 173 + index as u32) != 0
                {
                    gu!(0x56e6fc, panel, group, 1, gu!(0x550354, 1, 0, 1, 1));
                }
            }
        }
    }
    if let Some((owner, page)) = page
        && page.count != 0
        && unsafe { read::<u32>(owner, 88) } == 1
    {
        for (i, group) in ROWS.into_iter().enumerate() {
            unsafe { row(panel, group, &page.labels[i], i == page.selected as usize) };
        }
    }
    out
}
