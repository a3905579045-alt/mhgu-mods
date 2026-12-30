//! A bounded Zstd skippable frame. Only the inventory subset needed to
//! resolve a saved outfit is cached. It can never be loaded as a character.
use super::FILE_LIMIT;
use crate::{
    Result,
    character::{Save, System},
    content::Catalog,
    loadout::Snapshot,
    session::Session,
};
use alloc::{sync::Arc, vec, vec::Vec};
use twox_hash::XxHash64;

const MAGIC: [u8; 4] = 0x184D2A5Eu32.to_le_bytes();
const ZSTD: [u8; 4] = 0xFD2FB528u32.to_le_bytes();
const TAG: &[u8; 4] = b"NTP\x01";
const LIMIT: usize = 16 * 1024;
// Tag, compressed length, Zstd content checksum, summary and XXH64.
const FIXED: usize = 4 + 4 + 4 + 8;

fn checksum(bytes: &[u8]) -> u64 {
    XxHash64::oneshot(0, bytes)
}

fn current(save: &Save) -> Save {
    Save {
        version: save.version,
        character_id: save.character_id,
        generation: save.generation,
        preferred_system: save.preferred_system,
        next_id: save.next_id,
        outfit: save.outfit.clone(),
        instances: save
            .outfit
            .equipped
            .values()
            .map(|&id| (id, save.instances[&id].clone()))
            .collect(),
        armor_appearances: save.armor_appearances.clone(),
        migrations: save.migrations.clone(),
        armor_presets: Vec::new(),
        decorations: Default::default(),
        loadouts: Vec::new(),
        plugin_data: Default::default(),
    }
}

fn header(save: &Save, frame: &[u8]) -> Option<Vec<u8>> {
    let data = serde_json::to_vec(&current(save)).ok()?;
    let len = FIXED + data.len();
    if len > LIMIT || 8 + len + frame.len() > FILE_LIMIT {
        return None;
    }
    let mut out = Vec::with_capacity(8 + len);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&(len as u32).to_le_bytes());
    out.extend_from_slice(TAG);
    out.extend_from_slice(&(frame.len() as u32).to_le_bytes());
    out.extend_from_slice(&frame[frame.len() - 4..]);
    out.extend_from_slice(&data);
    out.extend_from_slice(&checksum(&out[8..]).to_le_bytes());
    Some(out)
}

pub(super) fn prepend(save: &Save, frame: Vec<u8>) -> Vec<u8> {
    // An unusually large customization cannot make a previously valid save fail.
    let Some(mut out) = header(save, &frame) else {
        return frame;
    };
    out.extend_from_slice(&frame);
    out
}

fn size(prefix: &[u8]) -> Option<usize> {
    let len = u32::from_le_bytes(prefix.get(4..8)?.try_into().ok()?) as usize;
    (prefix.starts_with(&MAGIC) && len <= LIMIT).then_some(len)
}

fn valid_payload(data: &[u8], frame_len: usize) -> bool {
    (FIXED..=LIMIT).contains(&data.len())
        && data.starts_with(TAG)
        && data[4..8] == (frame_len as u32).to_le_bytes()
        && data[data.len() - 8..] == checksum(&data[..data.len() - 8]).to_le_bytes()
}

pub(super) fn body(bytes: &[u8]) -> Result<&[u8]> {
    if bytes.starts_with(&ZSTD) {
        return Ok(bytes);
    }
    if let Some(frame) = size(bytes).and_then(|n| bytes.get(8 + n..))
        && frame.starts_with(&ZSTD)
    {
        return Ok(frame);
    }
    // A destroyed or partially lost prefix is only a preview miss. At LOAD
    // look for the first data frame within the maximum possible prefix.
    // Never retry past a bad data frame: the decoder must validate one
    // complete frame through EOF, including checksum and hunter identity.
    let end = bytes.len().min(8 + LIMIT + ZSTD.len());
    bytes[..end]
        .windows(ZSTD.len())
        .position(|magic| magic == ZSTD)
        .map(|start| &bytes[start..])
        .ok_or_else(|| "missing Zstd save frame".into())
}

/// Called after a verified full load. Upgrade a legacy file on the next
/// successful save, without scheduling a rewrite for an oversized summary.
pub(crate) fn needs_update(bytes: &[u8], save: &Save) -> bool {
    let Ok(frame) = body(bytes) else { return false };
    frame.len() >= 4 && header(save, frame).is_some_and(|prefix| !bytes.starts_with(&prefix))
}

pub struct Preview(Save);

impl Preview {
    /// Read only the skippable frame and four checksum bytes. No inventory
    /// decompression, backup recovery or registration of a live session.
    pub fn read(
        file_len: usize,
        character: u64,
        mut read: impl FnMut(usize, &mut [u8]) -> bool,
    ) -> Option<Self> {
        if !(8 + FIXED + 9..=FILE_LIMIT).contains(&file_len) || character == 0 {
            return None;
        }
        let mut prefix = [0; 8];
        read(0, &mut prefix).then_some(())?;
        let len = size(&prefix)?;
        if len < FIXED || 8 + len + 9 > file_len {
            return None;
        }
        let mut data = vec![0; len];
        let mut tail = [0; 4];
        if !read(8, &mut data)
            || !valid_payload(&data, file_len - 8 - len)
            || !read(file_len - 4, &mut tail)
            || data[8..12] != tail
        {
            return None;
        }
        let save: Save = serde_json::from_slice(&data[12..len - 8]).ok()?;
        save.validate(character).ok()?;
        (save.preferred_system == System::Newtype
            && save.outfit.equipped.len() == save.instances.len()
            && save.decorations.is_empty()
            && save.loadouts.is_empty()
            && save.armor_presets.is_empty()
            && save.plugin_data.is_empty())
        .then_some(Self(save))
    }

    /// Migration and socket checks affect only the detached copy. Its save is
    /// private so a caller cannot replace the real inventory with the preview.
    pub fn resolve(self, catalog: Arc<Catalog>) -> Option<Snapshot> {
        let session = Session::open(catalog, self.0.character_id, Some(self.0)).ok()?;
        session.snapshot().cloned()
    }
}
