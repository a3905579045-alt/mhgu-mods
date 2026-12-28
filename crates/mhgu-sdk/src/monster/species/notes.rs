//! Optional Hunter's Notes entry for a registered large monster.
use super::{Error, LANGUAGE_SLOTS, MonsterKind, SpeciesManager};
use core::ffi::{CStr, c_char};

/// Text by GU language slot. Missing slots fall back to English, then the first translation.
pub type NoteText = [Option<&'static CStr>; LANGUAGE_SLOTS];

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum NoteUnlock {
    Always,
    AfterHunt,
}

pub struct MonsterNote {
    pub description: NoteText,
    /// An empty translation array omits the third (hunting tips) page.
    pub tips: NoteText,
    pub unlock: NoteUnlock,
    /// GU monster classification (0..=13), or None for unknown.
    pub family: Option<u8>,
    /// Native danger stars (0..=8).
    pub danger: u8,
    pub capturable: bool,
}

impl MonsterNote {
    pub(in crate::monster) fn validate(&self) -> Result<(), Error> {
        if self.family.is_some_and(|f| f >= 14)
            || self.danger > 8
            || !self
                .description
                .iter()
                .flatten()
                .any(|text| !text.is_empty())
        {
            return Err(Error::InvalidDefinition);
        }
        Ok(())
    }
}

#[doc(hidden)]
#[repr(C)]
pub struct Registration {
    pub kind: MonsterKind,
    pub unlock: u8,
    pub family: u8,
    pub danger: u8,
    pub capturable: u8,
    pub description: [*const c_char; LANGUAGE_SLOTS],
    pub tips: [*const c_char; LANGUAGE_SLOTS],
}
#[doc(hidden)]
#[repr(C)]
pub struct Service {
    pub register: unsafe extern "C" fn(*const Registration) -> i32,
}

impl SpeciesManager {
    pub fn register_note(&self, kind: MonsterKind, note: &MonsterNote) -> Result<(), Error> {
        note.validate()?;
        let service = self.registry.notes;
        let pointers = |text: NoteText| text.map(|s| s.map_or(core::ptr::null(), CStr::as_ptr));
        let entry = Registration {
            kind,
            unlock: note.unlock as u8,
            family: note.family.unwrap_or(14),
            danger: note.danger,
            capturable: note.capturable.into(),
            description: pointers(note.description),
            tips: pointers(note.tips),
        };
        super::status(unsafe { (service.register)(&entry) })
    }
}
