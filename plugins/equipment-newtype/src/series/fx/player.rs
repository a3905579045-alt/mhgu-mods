//! Game-thread playback. GU owns the PEL and its children after submission.
use super::{Fx, clips::*};
use alloc::vec::Vec;
use core::{
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};
use mhgu_sdk::{
    hunter::Hunter,
    particle::{self, Anchor as Mount, BankSource},
    sync::Shared,
};

struct Unit {
    actor: u32,
    channel: Option<&'static Track>,
    handle: u32,
}

// Release may be synchronous inside stop_unit. Never lock the combat state,
// or keep the list locked across an engine call.
static LIVE: Shared<Vec<Unit>> = Shared::new(Vec::new());

extern "C" fn released(handle: u32) {
    LIVE.with(|units| {
        if let Some(i) = units.iter().position(|u| u.handle == handle) {
            units.swap_remove(i);
        }
    });
}

fn stop(actor: u32, track: Option<&Track>) {
    while let Some(unit) = LIVE.with(|units| {
        let i = units.iter().position(|u| {
            u.actor == actor && track.is_none_or(|t| u.channel.is_some_and(|s| ptr::eq(s, t)))
        })?;
        Some(units.swap_remove(i))
    }) {
        unsafe { particle::stop_unit(unit.handle) };
    }
}

fn ready() -> bool {
    static READY: AtomicBool = AtomicBool::new(false);
    if READY.load(Ordering::Acquire) {
        return true;
    }

    // Keep GU's type-5 draw and let the SDK restore the stage bindings.
    unsafe extern "C" fn matches(params: u32) -> bool {
        unsafe { particle::model_path_starts_with(params, br"effect\nt_armor\") }
    }
    unsafe extern "C" fn draw(
        native: particle::DrawModel,
        generator: u32,
        _: u32,
        context: u32,
        gain: u32,
    ) -> u32 {
        unsafe { native(generator, context, gain) }
    }
    static MODELS: particle::ModelRenderer = particle::ModelRenderer { matches, draw };
    if !particle::observe_release(released) || !particle::bind_model(&MODELS) {
        return false;
    }
    READY.store(true, Ordering::Release);
    true
}

struct Cue {
    track: &'static Track,
    part: usize,
    repeat: Option<usize>,
    point: Option<[f32; 3]>,
    remaining: f32,
    pending: u32,
}

impl Cue {
    fn new(track: &'static Track, part: usize, point: Option<[f32; 3]>) -> Self {
        Self {
            track,
            part,
            repeat: None,
            point,
            remaining: 0.,
            pending: 0,
        }
    }

    fn emit(&mut self, hunter: Hunter<'_>) {
        // Selectors are contiguous in the PEL. Each call below submits a
        // single bit of this route, sharing one temporary resource lookup.
        const SELECTORS: &[u8] = &[0, 0, 32, 0];
        let source = BankSource::new(self.track.path, SELECTORS);
        let Some(bank) = (unsafe { source.open() }) else {
            return;
        };
        let actor = hunter.actor_address();
        let body = hunter.character();
        let parent = if self.point.is_none() {
            body.particle_parent()
        } else {
            None
        };
        let first: usize = self.track.clips[..self.part]
            .iter()
            .map(|c| c.anchors.len())
            .sum();
        for (i, &anchor) in self.track.clips[self.part].anchors.iter().enumerate() {
            if self.pending & (1 << i) == 0 {
                continue;
            }
            let at = if let Some(joint) = anchor.joint() {
                let Some(parent) = parent else { continue };
                if joint >= 0 && body.joint_position(joint as u16).is_none() {
                    continue;
                }
                let offset = anchor.offset();
                if anchor.follows_pose() {
                    Mount::JointPose {
                        parent,
                        joint,
                        offset,
                    }
                } else {
                    Mount::Joint {
                        parent,
                        joint,
                        offset,
                    }
                }
            } else if let Some(point) = self.point {
                Mount::World(point, 0)
            } else {
                continue;
            };
            // Only the warning can be cancelled, never the bolt itself.
            let lead = ptr::eq(self.track, &THUNDER) && self.part == 0;
            let channel = (self.repeat.is_some() || lead).then_some(self.track);
            unsafe {
                bank.emit_layers(0, at, 1 << (first + i), |_, handle| {
                    self.pending &= !(1 << i);
                    LIVE.with(|units| {
                        units.push(Unit {
                            actor,
                            channel,
                            handle,
                        })
                    });
                });
            }
        }
    }

    fn tick(&mut self, hunter: Hunter<'_>, elapsed: f32) -> bool {
        if self.remaining <= 0. {
            self.restart();
        } else {
            self.remaining -= elapsed;
            if self.remaining <= 0. {
                let Some(next) = self.repeat else {
                    return false;
                };
                stop(hunter.actor_address(), Some(self.track));
                self.part = next;
                self.restart();
            }
        }
        // Retry only missing anchors, briefly. Never replay a late impact or
        // duplicate the left hand because the right hand wasn't ready yet.
        if self.pending != 0 {
            let age = self.track.clips[self.part].ticks() as f32 - self.remaining;
            if age <= 6. {
                self.emit(hunter);
            } else {
                self.pending = 0;
            }
        }
        self.repeat.is_some() || self.pending != 0
    }

    fn restart(&mut self) {
        let clip = self.track.clips[self.part];
        self.remaining = clip.ticks() as f32;
        self.pending = (1 << clip.anchors.len()) - 1;
    }
}

#[derive(Default)]
pub struct Player {
    actor: u32,
    area: Option<u8>,
    cues: Vec<Cue>,
    stop_lead: bool,
}

impl Player {
    pub fn set(&mut self, effect: Fx, stage: u8) {
        use Fx::*;
        let track = match effect {
            Wind => &WIND,
            Scales => &SCALES,
            Dragon => &DRAGON,
            Shield => &SHIELD,
            Bubble => &BUBBLE,
            Tempest => &TEMPEST,
            Kirin => &KIRIN,
            Fury => &FURY,
            Haze => &HAZE,
            Charge => &CHARGE,
            Cinder => &CINDER,
            Rage => &RAGE,
            Feather => &FEATHER,
            Frost => &FROST,
            _ => return,
        };
        let stage = stage.min(match effect {
            Rage => 3,
            Feather => 2,
            _ => 1,
        });
        let repeat = stage.checked_sub(1).map(|s| 2 * usize::from(s) + 1);
        if let Some(i) = self
            .cues
            .iter()
            .position(|c| c.repeat.is_some() && ptr::eq(c.track, track))
        {
            if self.cues[i].repeat == repeat {
                return;
            }
            let old = self.cues.swap_remove(i);
            stop(self.actor, Some(track));
            if old.remaining > 0. {
                match (effect, stage) {
                    (Wind | Dragon | Kirin | Fury | Haze | Cinder, 0) => self.queue(track, 2),
                    (Feather, 2) => self.queue(track, 4),
                    (Feather, 0) if old.repeat == Some(3) => self.queue(track, 6),
                    _ => (),
                }
            }
        }
        if let Some(next) = repeat {
            let mut cue = Cue::new(track, next - 1, None);
            cue.repeat = repeat;
            self.cues.push(cue);
        }
    }

    fn queue(&mut self, track: &'static Track, part: usize) {
        // Simultaneous body cues (e.g. several breaks in one frame) share
        // one flash. World hits at different contacts stay independent.
        if !self.cues.iter().any(|c| {
            ptr::eq(c.track, track) && c.part == part && c.repeat.is_none() && c.remaining == 0.
        }) {
            self.cues.push(Cue::new(track, part, None));
        }
    }

    pub fn play(&mut self, effect: Fx) {
        use Fx::*;
        match effect {
            Scales => self.queue(&SCALES, 2),
            Shield => self.queue(&SHIELD, 2),
            Tempest => self.queue(&TEMPEST, 2),
            Frost => self.queue(&FROST, 2),
            Gilt => self.queue(&GILT, 0),
            Gust => self.queue(&GUST, 0),
            Snow => self.queue(&SNOW, 0),
            Gold => self.queue(&GOLD, 0),
            Hunger => self.queue(&HUNGER, 0),
            Guard => self.queue(&GUARD, 0),
            Hone => self.queue(&HONE, 0),
            Glare(level @ 1..=3) => self.queue(&GLARE, usize::from(level - 1)),
            Chain => self.queue(&CHAIN, 0),
            _ => (),
        }
    }

    pub fn cancel_lead(&mut self) {
        self.cues
            .retain(|c| !ptr::eq(c.track, &THUNDER) || c.part != 0);
        self.stop_lead = true;
    }

    pub fn hit(&mut self, effect: Fx, position: [f32; 3]) {
        if !position.into_iter().all(f32::is_finite) {
            return;
        }
        use Fx::*;
        let (track, part) = match effect {
            Lead | Thunder => {
                self.cancel_lead();
                (&THUNDER, usize::from(effect == Thunder))
            }
            Bubble => {
                self.queue(&BUBBLE, 2);
                (&BUBBLE, 3)
            }
            Feather => (&FEATHER, 5),
            Cinder => (&CINDER, 3),
            Snow => (&SNOW, 1),
            Blast => (&BLAST, 0),
            Quake => (&QUAKE, 0),
            _ => return,
        };
        self.cues.push(Cue::new(track, part, Some(position)));
    }

    // Called only with the live quest actor supplied by the battle callback.
    pub fn tick(&mut self, actor: u32, elapsed: f32) {
        if actor == 0 || (self.actor != 0 && self.actor != actor) {
            self.clear();
            return;
        }
        // Third-hit warnings are invalidated by a strike, a different part
        // or target, or a timeout. Stop GU handles outside the contact lock.
        if core::mem::take(&mut self.stop_lead) {
            stop(actor, Some(&THUNDER));
        }
        if self.actor == 0 && self.cues.is_empty() {
            return;
        }
        let Some(hunter) = (unsafe { Hunter::from_raw(actor) }) else {
            return;
        };
        let area = hunter.area();
        let visible = hunter.in_displayed_area();
        if self.area.is_some_and(|old| old != area || !visible) {
            stop(actor, None);
            self.area = None;
            self.cues.retain_mut(|cue| {
                let Some(repeat) = cue.repeat else {
                    return false;
                };
                cue.part = repeat;
                cue.remaining = 0.;
                true
            });
        }
        if !visible || (!self.cues.is_empty() && !ready()) {
            self.cues.retain(|cue| cue.repeat.is_some());
            return;
        }
        self.actor = actor;
        self.area = Some(area);
        self.cues
            .retain_mut(|cue| cue.tick(hunter, elapsed.max(0.)));
    }

    pub fn clear(&mut self) {
        if self.actor != 0 {
            stop(self.actor, None);
        }
        self.actor = 0;
        self.area = None;
        self.stop_lead = false;
        self.cues.clear();
    }
}
