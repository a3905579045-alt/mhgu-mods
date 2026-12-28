//! GU 1.4 Hunter's Notes. Keep native bytes for retail rows and a wide index for custom notes.
use super::{CHARACTER, MonsterKind, REGISTRY, custom};
mod ui;
use alloc::{boxed::Box, ffi::CString, vec::Vec};
use core::{
    ffi::{CStr, c_char},
    mem,
};
use mhgu_sdk::{
    monster::species::{LANGUAGE_SLOTS, notes},
    sync::Shared,
};
pub(super) use ui::detail_name;

const MESSAGE_BASE: u32 = 0x4000;
// One note per valid packed large-monster ID. Even all variants fit in
// the signed message IDs used by GU and in the cursor's u16 total.
const _: () = assert!(MESSAGE_BASE + 2 * 255 * 16 <= i16::MAX as u32);
type Text = [Option<CString>; LANGUAGE_SLOTS];

// Layout of GU's 16-byte monster-list record at 162D9F0.
#[repr(C)]
#[derive(PartialEq, Eq)]
struct Row {
    name: u32,
    kind: MonsterKind,
    family: u8,
    danger: u8,
    description: i16,
    tips: i16,
    pages: u8,
    capturable: u8,
    calibrated_size: u8,
    reserved: u8,
}
const _: () = assert!(mem::size_of::<Row>() == 16);
struct Note {
    row: Row,
    after_hunt: bool,
    description: Text,
    tips: Text,
}
// Boxed rows and text remain at stable addresses across later registrations.
static NOTES: Shared<Vec<&'static Note>> = Shared::new(Vec::new());
pub(super) static SERVICE: notes::Service = notes::Service { register };

unsafe fn copy_text(raw: &[*const c_char; LANGUAGE_SLOTS]) -> Text {
    raw.map(|p| {
        if p.is_null() {
            None
        } else {
            let s = unsafe { CStr::from_ptr(p) };
            (!s.is_empty()).then(|| s.into())
        }
    })
}
unsafe extern "C" fn register(raw: *const notes::Registration) -> i32 {
    if !mhgu_sdk::service::on_game_thread() || raw.is_null() {
        return 2;
    }
    let def = unsafe { &*raw };
    let Some(layout) = REGISTRY.with(|registry| registry.defs.get(&def.kind).map(|d| d.layout))
    else {
        return 2;
    };
    let description = unsafe { copy_text(&def.description) };
    let tips = unsafe { copy_text(&def.tips) };
    if def.family > 14
        || def.danger > 8
        || def.capturable > 1
        || def.unlock > 1
        || description.iter().all(Option::is_none)
    {
        return 2;
    }
    let after_hunt = def.unlock == 1;
    let (status, first) = NOTES.with(|book| {
        if let Some(n) = book.iter().find(|n| n.row.kind == def.kind) {
            let same = n.after_hunt == after_hunt
                && n.description == description
                && n.tips == tips
                && n.row.family == def.family
                && n.row.danger == def.danger
                && n.row.capturable == def.capturable;
            return (i32::from(!same), false);
        }
        let key = (MESSAGE_BASE as usize + 2 * book.len()) as i16;
        let pages = if tips.iter().any(Option::is_some) {
            3
        } else {
            2
        };
        let row = Row {
            name: layout,
            kind: def.kind,
            family: def.family,
            danger: def.danger,
            description: key,
            tips: key + 1,
            pages,
            capturable: def.capturable,
            calibrated_size: 0,
            reserved: 0,
        };
        book.push(Box::leak(Box::new(Note {
            row,
            after_hunt,
            description,
            tips,
        })));
        (0, book.len() == 1)
    });
    if first {
        custom::install_display();
        ui::install();
    }
    status
}

pub(super) fn message(key: u32) -> Option<u32> {
    let key = key.checked_sub(MESSAGE_BASE)? as usize;
    NOTES.with(|notes| {
        let note = notes.get(key / 2)?;
        let text = if key % 2 == 0 {
            &note.description
        } else {
            &note.tips
        };
        text.get(custom::current_language())
            .and_then(Option::as_ref)
            .or(text[1].as_ref())
            .or_else(|| text.iter().flatten().next())
            .map(|s| s.as_ptr() as u32)
    })
}

fn visible_indices() -> Vec<u16> {
    NOTES.with(|notes| {
        CHARACTER.with(|ch| {
            notes
                .iter()
                .enumerate()
                .filter(|(_, n)| {
                    !n.after_hunt
                        || ch
                            .species_records
                            .get(&n.row.kind.get())
                            .is_some_and(|r| r[2] != 0 || r[3] != 0)
                })
                .map(|(i, _)| i as u16)
                .collect()
        })
    })
}
