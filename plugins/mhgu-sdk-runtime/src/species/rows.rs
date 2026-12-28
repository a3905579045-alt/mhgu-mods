//! GU indexes the resource directory with the full layout, but caches only its
//! low byte on the actor. Only the full layout and private resource key identify a row.
use super::MonsterKind;
use alloc::{boxed::Box, vec::Vec};
use core::sync::atomic::{AtomicU32, Ordering};
use mhgu_sdk::monster::species::ResourceKeys;

pub(super) const FIRST: usize = 137;
pub(super) const MARKER: u32 = 0xfe;
const DIRECT: usize = MARKER as usize - FIRST;
const BANKS: usize = 127;
const PAGE: usize = 256;
const PREFIX: u32 = 0x4000_0000;
const _: () = assert!(BANKS <= FIRST && BANKS < 128);

// The first 117 rows keep layouts/key bytes 137..=253. Each further row
// uses layout 0x01fe..=0x7ffe (positive i16) and an unused key byte 0..=126.
// Neither 0xfe nor 0xff is a real layout.
#[derive(Clone, Copy)]
pub(super) struct Row(usize);

impl Row {
    pub(super) fn next(count: usize) -> Option<Self> {
        (count < DIRECT + BANKS).then_some(Self(count))
    }

    pub(super) fn layout(self) -> u32 {
        if self.0 < DIRECT {
            (FIRST + self.0) as u32
        } else {
            ((self.0 - DIRECT + 1) as u32) << 8 | MARKER
        }
    }

    pub(super) fn from_layout(layout: u32) -> Option<Self> {
        let n = layout as usize;
        if (FIRST..MARKER as usize).contains(&n) {
            return Some(Self(n - FIRST));
        }
        let bank = n >> 8;
        if layout & 255 == MARKER && (1..=BANKS).contains(&bank) {
            return Some(Self(DIRECT + bank - 1));
        }
        None
    }

    fn key(self, slot: usize) -> u32 {
        let code = if self.0 < DIRECT {
            FIRST + self.0
        } else {
            self.0 - DIRECT
        };
        PREFIX | (code as u32) << 8 | slot as u32
    }

    pub(super) fn from_key(key: u32) -> Option<(Self, usize)> {
        if key & 0xffff_0000 != PREFIX {
            return None;
        }
        let code = ((key >> 8) & 255) as usize;
        let row = if code < BANKS {
            Self(DIRECT + code)
        } else {
            Self::from_layout(code as u32)?
        };
        Some((row, (key & 255) as usize))
    }
}

// Kept under the same lock as the definitions. Pure template reuse never
// enters this index, and a failed registration cannot leave a gap.
pub(super) struct Rows {
    owners: Vec<MonsterKind>,
    table: &'static [AtomicU32],
}

impl Rows {
    pub(super) const fn new() -> Self {
        Self {
            owners: Vec::new(),
            table: &[],
        }
    }

    pub(super) fn len(&self) -> usize {
        self.owners.len()
    }

    pub(super) fn owner(&self, row: Row) -> Option<MonsterKind> {
        self.owners.get(row.0).copied()
    }

    pub(super) fn contains_cached(&self, layout: u32) -> bool {
        if layout == MARKER {
            return self.len() > DIRECT;
        }
        Row::from_layout(layout).is_some_and(|row| row.0 < self.len())
    }

    pub(super) fn publish(
        &mut self,
        row: Row,
        kind: MonsterKind,
        inherit: Option<u32>,
        keys: &ResourceKeys,
    ) {
        debug_assert_eq!(row.0, self.len());
        let address = (forge::mem::text_addr() + 0x1839618) as *mut u32;
        let directory = unsafe { AtomicU32::from_ptr(address) };
        // GU 1.4 publishes a directory of 137 pointer-sized words at startup.
        let old = if self.table.is_empty() {
            let retail = directory.load(Ordering::Acquire) as *const AtomicU32;
            unsafe { core::slice::from_raw_parts(retail, FIRST) }
        } else {
            self.table
        };
        let inherited = inherit.and_then(|index| {
            let ptr = old[index as usize].load(Ordering::Acquire) as *const [u32; 51];
            unsafe { ptr.as_ref() }
        });
        let slots = core::array::from_fn::<_, 51, _>(|slot| {
            if keys.present[slot / 32] & (1 << (slot % 32)) != 0 {
                row.key(slot)
            } else {
                inherited.map_or(u32::MAX, |base| base[slot])
            }
        });
        let ptr = Box::into_raw(Box::new(slots)) as u32;
        let index = row.layout() as usize;
        self.owners.push(kind);
        if index < old.len() {
            old[index].store(ptr, Ordering::Release);
            return;
        }
        // Publish a fully populated replacement only twice. Retain the old
        // 1 KiB table for any GU reader that already loaded its address.
        let size = if index < PAGE {
            PAGE
        } else {
            (BANKS + 1) * PAGE
        };
        let mut table = Vec::with_capacity(size);
        table.extend(
            old.iter()
                .map(|entry| AtomicU32::new(entry.load(Ordering::Acquire))),
        );
        table.resize_with(size, AtomicU32::default);
        *table[index].get_mut() = ptr;
        self.table = table.leak();
        directory.store(self.table.as_ptr() as u32, Ordering::Release);
    }
}
