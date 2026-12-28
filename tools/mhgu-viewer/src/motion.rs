//! Switch rMotionList (LMT v67, 32-bit offsets). Read headers for the picker,
//! then expand just the selected clip, keeping the original sparse key times.

use std::io::Cursor;

use anyhow::{Context, Result, ensure};
use binrw::BinRead;
use mhgu_resource::lmt::baked::{ClipHeader, Directory, EventGroup, Run, TrackHeader};

mod curve;
#[cfg(test)]
mod tests;

#[derive(Debug, serde::Serialize)]
pub struct Slot {
    pub slot: usize,
    pub frames: u32,
    pub loop_frame: Option<u32>,
    pub tracks: usize,
}

#[derive(Debug, serde::Serialize)]
pub struct Clip {
    pub frames: u32,
    pub loop_frame: Option<u32>,
    pub tracks: Vec<Track>,
    pub events: Vec<Event>,
    pub warnings: Vec<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct Track {
    /// MOD logical bone ID. 255 targets a separate parent of the skeleton.
    pub bone: u8,
    /// 0/3 rotation, 1/4 translation, 2/5 scale. 3–5 are root channels.
    pub channel: u8,
    /// Strictly increasing frame numbers. Hold a single sample for the clip.
    pub times: Vec<f32>,
    /// Unit xyzw quaternions (shortest-arc slerp), otherwise xyz (lerp).
    pub values: Vec<f32>,
}

/// Onset of an event bit. Kinds are local to their group and can include zero.
#[derive(Debug, serde::Serialize)]
pub struct Event {
    pub frame: u32,
    pub group: usize,
    pub kind: u16,
}

// Limit work even if many records alias the same bytes. Frame numbers must
// remain distinct when converted to f32 for the renderer.
const MAX_FRAMES: u32 = 1 << 24;
const MAX_TRACKS: u32 = 4096;
const MAX_KEYS: usize = 1_000_000;
const MAX_RUNS: u32 = 65_536;
const MAX_EVENTS: usize = 65_536;

struct Bank<'a> {
    data: &'a [u8],
    directory: Directory,
}

impl<'a> Bank<'a> {
    fn new(data: &'a [u8]) -> Result<Self> {
        let directory =
            Directory::read_le(&mut Cursor::new(data)).context("invalid LMT v67 directory")?;
        Ok(Self { data, directory })
    }

    fn tail(&self, offset: u32) -> Result<&'a [u8]> {
        let start = offset as usize;
        ensure!(
            start >= 8 + 4 * self.directory.offsets.len() && start < self.data.len(),
            "invalid LMT offset {start:#x}"
        );
        Ok(&self.data[start..])
    }

    fn header(&self, slot: usize) -> Result<ClipHeader> {
        let &offset = self
            .directory
            .offsets
            .get(slot)
            .context("slot outside LMT directory")?;
        ensure!(offset != 0, "empty LMT slot {slot}");
        let header = ClipHeader::read_le(&mut Cursor::new(self.tail(offset)?))
            .with_context(|| format!("truncated LMT slot {slot}"))?;
        ensure!(
            (1..=MAX_FRAMES).contains(&header.frames),
            "invalid frame count in LMT slot {slot}"
        );
        ensure!(
            header.track_count <= MAX_TRACKS,
            "too many tracks in LMT slot {slot}"
        );
        Ok(header)
    }
}

fn loop_frame(header: &ClipHeader) -> Option<u32> {
    (header.loop_frame < header.frames).then_some(header.loop_frame)
}

/// Preserve the directory indices, including gaps. An unreadable header must
/// not hide unrelated clips in the same bank.
pub fn slots(data: &[u8]) -> Result<Vec<Slot>> {
    let bank = Bank::new(data)?;
    let mut slots = Vec::new();
    let mut invalid = None;
    for (slot, &offset) in bank.directory.offsets.iter().enumerate() {
        if offset == 0 {
            continue;
        }
        match bank.header(slot) {
            Ok(header) => slots.push(Slot {
                slot,
                frames: header.frames,
                loop_frame: loop_frame(&header),
                tracks: header.track_count as usize,
            }),
            Err(error) => invalid = Some(error),
        }
    }
    if slots.is_empty()
        && let Some(error) = invalid
    {
        return Err(error);
    }
    Ok(slots)
}

pub fn decode(data: &[u8], slot: usize) -> Result<Clip> {
    let bank = Bank::new(data)?;
    let header = bank.header(slot)?;
    let mut clip = Clip {
        frames: header.frames,
        loop_frame: loop_frame(&header),
        tracks: Vec::with_capacity(header.track_count as usize),
        events: Vec::new(),
        warnings: Vec::new(),
    };
    if header.loop_frame != u32::MAX && clip.loop_frame.is_none() {
        clip.warnings
            .push(format!("invalid loop frame {}", header.loop_frame));
    }
    if header.track_count != 0
        && let Err(error) = clip.read_tracks(&bank, &header)
    {
        clip.warnings.push(format!("LMT track table: {error}"));
    }
    if header.events_offset != 0 {
        for group in 0..4 {
            if let Err(error) = clip.read_group(&bank, header.events_offset, group) {
                clip.warnings
                    .push(format!("LMT event group {group}: {error}"));
            }
        }
        clip.events.sort_by_key(|event| event.frame);
    }
    Ok(clip)
}

impl Clip {
    fn read_tracks(&mut self, bank: &Bank<'_>, header: &ClipHeader) -> Result<()> {
        let mut table = Cursor::new(bank.tail(header.tracks_offset)?);
        let mut remaining = MAX_KEYS;
        for index in 0..header.track_count {
            let row = TrackHeader::read_le(&mut table).context("truncated track header")?;
            match curve::decode(bank, &row, self.frames, &mut remaining) {
                Ok(track) => self.tracks.push(track),
                Err(error) => {
                    let fallback = curve::constant(&row);
                    let action = if let Ok(track) = fallback {
                        self.tracks.push(track);
                        "using reference pose"
                    } else {
                        "skipped"
                    };
                    self.warnings.push(format!(
                        "LMT track {index} (bone {}, channel {}, codec {}): {error}, {action}",
                        row.bone, row.usage, row.kind
                    ));
                }
            }
        }
        Ok(())
    }

    fn read_group(&mut self, bank: &Bank<'_>, offset: u32, group: usize) -> Result<()> {
        let start = offset
            .checked_add(group as u32 * 72)
            .context("offset overflow")?;
        let entry = EventGroup::read_le(&mut Cursor::new(bank.tail(start)?))
            .context("truncated event group")?;
        if entry.run_count == 0 {
            return Ok(());
        }
        ensure!(entry.run_count <= MAX_RUNS, "too many event runs");
        let mut runs = Cursor::new(bank.tail(entry.runs_offset)?);
        let mut frame = 0u32;
        let mut active = 0;
        for _ in 0..entry.run_count {
            let run = Run::read_le(&mut runs).context("truncated event run")?;
            ensure!(
                run.frames > 0 && run.frames <= self.frames - frame,
                "invalid run at frame {frame}"
            );
            // A second bit may turn on while the first stays active.
            let mut starts = run.mask & !active;
            while starts != 0 {
                ensure!(self.events.len() < MAX_EVENTS, "event limit exceeded");
                self.events.push(Event {
                    frame,
                    group,
                    kind: entry.kinds[starts.trailing_zeros() as usize],
                });
                starts &= starts - 1;
            }
            active = run.mask;
            frame += run.frames;
        }
        ensure!(frame == self.frames, "event timeline ends at frame {frame}");
        Ok(())
    }
}
