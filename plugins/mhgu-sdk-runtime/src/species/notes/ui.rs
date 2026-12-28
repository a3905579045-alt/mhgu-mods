//! GU 1.4 monster list, paging cursor and detail panel.
use super::{NOTES, Row, visible_indices};
use crate::gu::{gu, read, set};
use core::{mem, ptr};

const PAGE: u32 = 8;
const CUSTOM: u8 = 0xff;

pub(super) fn install() {
    let base = forge::mem::text_addr();
    forge::install_hook!(base, build_list);
    forge::install_hook!(base, init_list);
    forge::install_hook!(base, draw_list);
    forge::install_hook!(base, selected_row);
    forge::install_hook!(base, detail);
}

// The leading bytes remain usable by GU's 5B0D28: 0xff matches none of
// the retail-only hint unlocks. Full note indices follow in the same UI
// allocation, freed by GU on rebuild (5B0B48) or destruction (5B0774).
struct List {
    buf: u32,
    count: u32,
}

impl List {
    unsafe fn extended(panel: u32) -> Option<Self> {
        if panel == 0 || unsafe { read::<u8>(panel, 96) } == 0 {
            return None;
        }
        let buf = unsafe { read::<u32>(panel, 88) };
        let count = unsafe { read::<u32>(panel, 92) };
        if buf == 0 || count == 0 || unsafe { read::<u8>(buf, count - 1) } != CUSTOM {
            return None;
        }
        Some(Self { buf, count })
    }

    fn tag(&self, index: u32) -> u8 {
        debug_assert!(index < self.count);
        unsafe { read(self.buf, index) }
    }

    fn custom(&self, index: u32) -> Option<&'static Row> {
        if self.tag(index) != CUSTOM {
            return None;
        }
        let note = unsafe { read::<u16>(self.buf, self.count + 2 * index) };
        NOTES.with(|book| book.get(usize::from(note)).map(|note| &note.row))
    }
}

#[forge::hook(offset = 0x5b0b48)]
unsafe fn build_list(panel: u32) -> u32 {
    let retail = original!(panel);
    let visible = visible_indices();
    if visible.is_empty() {
        return retail;
    }
    unsafe {
        let count = retail + visible.len() as u32;
        let heap = gu!(0x7aa47c, forge::mem::text_addr() + 0x191eb18);
        let vt = read(heap, 0);
        let allocate: extern "C" fn(u32, u32, u32) -> u32 = mem::transmute(read::<u32>(vt, 28));
        let buf = allocate(heap, 3 * count, 16);
        if buf == 0 {
            return retail;
        }
        let old: u32 = read(panel, 88);
        if old != 0 {
            ptr::copy_nonoverlapping(old as *const u8, buf as *mut u8, retail as usize);
            let free: extern "C" fn(u32, u32) = mem::transmute(read::<u32>(vt, 52));
            free(heap, old);
        }
        for (i, index) in visible.into_iter().enumerate() {
            let pos = retail + i as u32;
            set(buf, pos, CUSTOM);
            set(buf, count + 2 * pos, index);
        }
        set(panel, 88, buf);
        set(panel, 92, count);
        set(panel, 80, count.min(255) as u8);
        set(panel, 96, 1u8);
        count
    }
}

// 5AEC2C is shared with other lists. Only the monster panel (1770010)
// needs its byte-sized count replaced in the 16-bit native paging cursor.
#[forge::hook(offset = 0x5aec2c)]
unsafe fn init_list(panel: u32, cursor: u32) -> u32 {
    let result = original!(panel, cursor);
    unsafe {
        if read::<u32>(panel, 0) == forge::mem::text_addr() + 0x1770010
            && let Some(list) = List::extended(panel)
            && list.count > 255
        {
            gu!(0x54ee34, cursor, list.count, 2);
        }
    }
    result
}

unsafe fn cursor(panel: u32, method: u32) -> u32 {
    unsafe {
        let c = read(panel, 76);
        let f: extern "C" fn(u32) -> u32 = mem::transmute(read::<u32>(read(c, 0), method));
        f(c)
    }
}

unsafe fn selected(panel: u32) -> Option<&'static Row> {
    let list = unsafe { List::extended(panel) }?;
    // A stale selection after a shorter rebuild must not fall through to
    // 5B0CF4's unchecked byte lookup. The final entry is always custom.
    let index = unsafe { cursor(panel, 56) }.min(list.count - 1);
    list.custom(index)
}

pub(in crate::species) unsafe fn detail_name(panel: u32) -> Option<u32> {
    unsafe { selected(read(panel, 88)) }.map(|row| row.name)
}

#[forge::hook(offset = 0x5b0cf4)]
unsafe fn selected_row(panel: u32) -> u32 {
    if let Some(row) = unsafe { selected(panel) } {
        return ptr::from_ref(row) as u32;
    }
    original!(panel)
}

#[forge::hook(offset = 0x5b083c)]
unsafe fn draw_list(panel: u32) -> u32 {
    let Some(list) = (unsafe { List::extended(panel) }) else {
        return original!(panel);
    };
    unsafe {
        let first = cursor(panel, 36) * PAGE;
        let current = cursor(panel, 56);
        if first >= list.count || current >= list.count {
            return 0;
        }
        let end = (first + PAGE).min(list.count);
        // Retail entries always precede custom entries. A fully retail
        // page is safe for the native byte table and unread bitmaps.
        if list.tag(end - 1) != CUSTOM && list.tag(current) != CUSTOM {
            return original!(panel);
        }
        draw_page(panel, &list, first, current)
    }
}

// GU computes min(byte_count, first + 8) - first, which underflows past
// page 32. Use the same groups and widgets with the full count instead.
unsafe fn draw_page(panel: u32, list: &List, first: u32, current: u32) -> u32 {
    unsafe {
        let base = forge::mem::text_addr();
        let player: u32 = read(base, 0x1897f78);
        let messages: u32 = read(base, 0x1899220);
        let layout: u32 = read(panel, 36);
        gu!(0x56e528, panel, 20, 1);
        gu!(0x56e528, panel, 17, 0);
        let title = gu!(0x55bc4c, messages, 9, 16);
        gu!(0x56e808, panel, 5, 3, title);
        for slot in 0..PAGE {
            let row: u32 = read(base + 0x162545c, slot * 4);
            let badge: u32 = read(base + 0x16255dc, slot * 4);
            let index = first + slot;
            let visible = index < list.count;
            gu!(0x54533c, layout, row, u32::from(visible));
            if !visible {
                gu!(0x56e528, panel, badge, 0);
                continue;
            }
            let tag = list.tag(index);
            let (name, unread) = if tag == CUSTOM {
                let Some(note) = list.custom(index) else {
                    gu!(0x54533c, layout, row, 0);
                    gu!(0x56e528, panel, badge, 0);
                    continue;
                };
                (note.name, false)
            } else {
                let i = u32::from(tag);
                (
                    read(base + 0x162d9f0, i * 16),
                    read::<u32>(player + 13760, 4 * (i / 32)) & (1 << (i % 32)) != 0,
                )
            };
            gu!(0x56e538, panel, row, 1_000_051);
            gu!(0x56e530, panel, row, 1, 1);
            let color = gu!(0x550354, 1, 0, 0, 0);
            gu!(0x56e6fc, panel, row, 1, color);
            let label = gu!(0x55bc4c, messages, 3, name);
            gu!(0x56e808, panel, row, 1, label);
            gu!(0x56e528, panel, badge, u32::from(unread));
        }
        let selected = list.tag(current);
        if selected != CUSTOM {
            let at = player + 13760 + 4 * u32::from(selected / 32);
            set(at, 0, read::<u32>(at, 0) & !(1 << (selected % 32)));
        }
        0
    }
}

// GU's size calibration table contains only retail monsters. Display the saved
// scale relative to the base specimen without inventing a length or crown.
#[forge::hook(offset = 0x5b20b0)]
unsafe fn detail(panel: u32) -> u32 {
    let result = original!(panel);
    unsafe {
        let list = read(panel, 88);
        if list == 0 || cursor(panel, 36) != 0 {
            return result;
        }
        let Some(row) = selected(list) else {
            return result;
        };
        let record = crate::species::player_record(row.kind.get().into()).unwrap_or_default();
        let messages = read(forge::mem::text_addr(), 0x1899220);
        for (label, value, size) in [(5, 15, record[0]), (6, 16, record[1])] {
            gu!(0x56e530, panel, 4, label, 1);
            gu!(0x56e530, panel, 4, value, 1);
            let text = gu!(0x55bc4c, messages, 17, label - 1);
            gu!(0x56e808, panel, 4, label, text);
            if size != 0 {
                gu!(
                    0x56e7b8,
                    panel,
                    4,
                    value,
                    c"%u%%".as_ptr() as u32,
                    u32::from(size)
                );
            } else {
                let unknown = gu!(0x55bc4c, messages, 1, 159);
                gu!(0x56e808, panel, 4, value, unknown);
            }
        }
    }
    result
}
