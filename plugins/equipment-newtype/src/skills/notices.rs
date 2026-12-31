//! The game thread samples the actual effects. Render only a detached frame,
//! never a combat object, and never acquire focus from the equipment menus.
use crate::menu::widgets::{GOLD, MINT, PALE, WHITE, marker};
use alloc::{collections::VecDeque, format, string::String, sync::Arc};
use equipment_newtype_core::{content::Catalog, loadout::Snapshot};
use mhgu_sdk::{equipment::modifiers::condition::*, equipment_session as host, sync::Shared};
use mhgu_ui::canvas::{Align::Left, Canvas, Rect};

const POLISH: u32 = 1 << 29;
const ADRENALINE: u32 = 1 << 30;
const AFFLICTED: u32 = 1 << 31;
const EFFECTS: [(u32, &str); 14] = [
    (ENRAGED, "agitator"),
    (ENRAGED, "defiance"),
    (FULL_HEALTH, "peak_performance"),
    (RED_HEALTH, "resentment"),
    (LOW_HEALTH, "heroics"),
    (FAINTED, "fortify"),
    (COMBAT_BONUS, "latent_power"),
    (FULL_STAMINA, "maximum_might"),
    (TIMED_GUARD, "offensive_guard"),
    (STANCE_CHANGE, "critical_draw"),
    (RECOVERED, "coalescence"),
    (POLISH, "protective_polish"),
    (ADRENALINE, "adrenaline"),
    (AFFLICTED, "resuscitate"),
];

pub(crate) fn enabled(s: &Snapshot) -> bool {
    EFFECTS.iter().any(|(_, id)| s.level(id) != 0)
        || s.set_level("s635") != 0
        || crate::series::timed(s).next().is_some()
}

static FRAME: Shared<Option<Arc<Canvas>>> = Shared::new(None);

pub(crate) fn frame() -> Option<Arc<Canvas>> {
    FRAME.with(|f| f.clone())
}

struct Notice {
    bit: u32,
    text: String,
    started: bool,
    remaining: f32,
}

#[derive(Default)]
pub(crate) struct Notices {
    pub enabled: bool,
    active: u32,
    lines: VecDeque<Notice>,
}

impl Notices {
    pub fn clear(&mut self) {
        self.lines.clear();
        self.active = 0;
        self.enabled = false;
        drop(FRAME.with(Option::take));
    }

    pub fn tick(&mut self, actor: u32, elapsed: f32, snapshot: &Snapshot, catalog: &Catalog) {
        if !self.enabled {
            return;
        }
        let state = host::active_effects(actor);
        let mut active = state.conditions;
        if state.sharpness_lock {
            active |= POLISH;
        }
        if state.stamina_recovery {
            active |= ADRENALINE;
        }
        if state.ailment_mitigation {
            active |= AFFLICTED;
        }
        let changed = self.active ^ active;
        self.active = active;
        for line in &mut self.lines {
            line.remaining -= elapsed;
        }
        let expired = self.lines.front().is_some_and(|n| n.remaining <= 0.);
        if !expired && changed == 0 {
            return;
        }
        // A quick heal can reactivate a skill while its end notice is still visible.
        self.lines
            .retain(|n| n.remaining > 0. && changed & n.bit == 0);
        let skills = EFFECTS.into_iter().filter_map(|(bit, id)| {
            // The two rage notices share an edge, but either skill can stand alone.
            if bit == ENRAGED && snapshot.level(id) == 0 {
                return None;
            }
            let name = &catalog.skills.get(id)?.name;
            Some((bit, name))
        });
        let series = crate::series::timed(snapshot).filter_map(|(bit, id)| {
            let count = *snapshot.counts.get(id)?;
            let (_, bonus) = catalog.series.get(id)?.active(count)?;
            Some((bit, &bonus.name))
        });
        for (bit, name) in skills.chain(series) {
            if changed & bit == 0 {
                continue;
            }
            let started = active & bit != 0;
            let verb = if started { "发动" } else { "效果结束" };
            self.lines.push_back(Notice {
                bit,
                text: format!("「{name}」{verb}"),
                started,
                remaining: 180.,
            });
        }
        while self.lines.len() > 4 {
            self.lines.pop_front();
        }
        let frame = (!self.lines.is_empty()).then(|| {
            let mut c = Canvas::default();
            for (index, line) in self.lines.iter().rev().enumerate() {
                let y = 467 - index as i32 * 43;
                let color = if line.started { MINT } else { GOLD };
                let r = Rect(952, y, 306, 38);
                c.gradient(r, 0xee161510, 0xb8100f0b);
                c.fill(Rect(952, y, 3, 38), color);
                c.fill(Rect(955, y, 303, 1), 0x48c5a866);
                c.fill(Rect(955, y + 37, 303, 1), 0x38887448);
                marker(&mut c, 974, y + 19, color);
                c.label(
                    Rect(988, y, 264, 38),
                    19,
                    if line.started { WHITE } else { PALE },
                    Left,
                    &line.text,
                );
            }
            Arc::new(c)
        });
        FRAME.with(|f| *f = frame);
    }
}
