//! Immutable event bindings and per-hunter state. No manifest lookups on a hit.
use crate::{
    Result,
    character::Id,
    loadout::Snapshot,
    stat::{Modifier, Stat, Stats, settle},
};
use alloc::{string::String, vec::Vec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Equipment,
    Appearance,
    Skill,
    SetBonus,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Origin {
    Equipment(Id),
    Appearance(Id, String),
    Skill(String),
    SetBonus(String, u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    WeaponDrawn,
    AfterDraw { seconds: u16 },
}

impl Condition {
    fn active(self, drawn: bool, elapsed: f32) -> bool {
        drawn
            && match self {
                Self::WeaponDrawn => true,
                Self::AfterDraw { seconds } => elapsed < f32::from(seconds) * 60.,
            }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    GuardThenMelee,
    MeleeHit,
    Evade,
    Guard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    RestoreSharpness(u16),
    Reload(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Vfx,
    Sfx,
    Material,
    Motion,
    Loop,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    #[serde(rename = "type")]
    pub kind: Kind,
    pub id: String,
    #[serde(default)]
    pub preview: bool,
    /// Local binding for this session only. Never serialized or copied across NROs.
    #[serde(skip)]
    pub binding: Option<usize>,
}
impl Cue {
    fn sustained(&self) -> bool {
        self.kind != Kind::Sfx
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    pub id: String,
    pub source: Source,
    #[serde(default, rename = "while")]
    pub condition: Option<Condition>,
    /// Additive percentage of the elemental component of each resolved hit.
    #[serde(default, skip_serializing_if = "zero")]
    pub element_damage_bonus: u16,
    #[serde(default)]
    pub modifiers: Vec<Modifier>,
    #[serde(default)]
    pub trigger: Option<Trigger>,
    #[serde(default)]
    pub action: Option<Action>,
    #[serde(default)]
    pub on_enter: Vec<Cue>,
    #[serde(default)]
    pub on_exit: Vec<Cue>,
    #[serde(default)]
    pub on_trigger: Vec<Cue>,
}

fn zero(n: &u16) -> bool {
    *n == 0
}

impl Effect {
    pub fn timed(&self) -> bool {
        matches!(self.condition, Some(Condition::AfterDraw { .. }))
    }

    pub(crate) fn validate(&self, allowed: &[Source]) -> Result<()> {
        if !allowed.contains(&self.source)
            || self.id.is_empty()
            || (self.source == Source::Appearance
                && (!self.modifiers.is_empty() || self.action.is_some() || self.element_damage_bonus != 0))
            || matches!(self.condition, Some(Condition::AfterDraw { seconds: 0 }))
            || (self.element_damage_bonus != 0 && self.condition.is_none())
            // Timed damage is applied to the hit, not to either cached stance panel.
            || (self.timed() && !self.modifiers.is_empty())
            || (self.trigger.is_none() && (self.action.is_some() || !self.on_trigger.is_empty()))
            || self
                .on_exit
                .iter()
                .chain(&self.on_trigger)
                .any(Cue::sustained)
        {
            return Err("invalid effect source or lifecycle".into());
        }
        for m in &self.modifiers {
            m.validate()?;
            if matches!(
                m.stat,
                Stat::SocketLevel(_) | Stat::Skill(_) | Stat::Feature(_) | Stat::Name | Stat::Model
            ) {
                return Err("invalid battle target".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub origin: Origin,
    pub effect: Effect,
}

/// The renderer owns the returned handles. A missing asset simply yields None.
pub trait Feedback {
    fn play(&mut self, cue: &Cue) -> Option<u32>;
    fn stop(&mut self, handle: u32);
    fn perform(&mut self, action: Action) -> bool;
}

struct Live {
    binding: Binding,
    handles: Vec<u32>,
    active: bool,
    armed: bool,
}
impl Live {
    fn start(&mut self, output: &mut impl Feedback, one_shots: bool) {
        self.active = true;
        for cue in &self.binding.effect.on_enter {
            if !cue.sustained() {
                if one_shots {
                    output.play(cue);
                }
            } else if let Some(handle) = output.play(cue) {
                self.handles.push(handle);
            }
        }
    }
    fn release(&mut self, output: &mut impl Feedback) {
        for handle in self.handles.drain(..) {
            output.stop(handle);
        }
    }
    fn end(&mut self, output: &mut impl Feedback, one_shots: bool) {
        if !self.active {
            return;
        }
        self.release(output);
        self.active = false;
        self.armed = false;
        if one_shots {
            for cue in &self.binding.effect.on_exit {
                output.play(cue);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Draw,
    Sheathe,
    Guard,
    MeleeHit,
    Evade,
}

#[derive(Default)]
pub struct Battle {
    drawn: bool,
    draw_elapsed: f32,
    base: Stats,
    held: Stats,
    effects: Vec<Live>,
    stance: Vec<usize>,
    guard: Vec<usize>,
    hit: Vec<usize>,
    evade: Vec<usize>,
}

impl Battle {
    pub fn is_drawn(&self) -> bool {
        self.drawn
    }
    pub fn stats(&self) -> &Stats {
        if self.drawn { &self.held } else { &self.base }
    }

    pub fn element_damage_bonus(&self) -> u16 {
        self.stance
            .iter()
            .map(|&i| &self.effects[i])
            .filter(|live| live.active)
            .fold(0u16, |sum, live| {
                sum.saturating_add(live.binding.effect.element_damage_bonus)
            })
    }

    pub fn ticking(&self) -> bool {
        self.stance.iter().any(|&i| {
            let live = &self.effects[i];
            live.active && live.binding.effect.timed()
        })
    }

    pub fn changes_panel(&self) -> bool {
        self.stance
            .iter()
            .any(|&i| !self.effects[i].binding.effect.modifiers.is_empty())
    }

    /// GU passes elapsed 60 Hz units, including fractional or skipped steps.
    /// An expired bonus stays spent until the next real draw transition.
    pub fn advance(&mut self, elapsed: f32, output: &mut impl Feedback) {
        if !self.drawn || !elapsed.is_finite() || elapsed <= 0. {
            return;
        }
        self.draw_elapsed += elapsed;
        for &i in &self.stance {
            let live = &mut self.effects[i];
            if live.active
                && live
                    .binding
                    .effect
                    .condition
                    .is_some_and(|c| !c.active(true, self.draw_elapsed))
            {
                live.end(output, true);
            }
        }
    }

    /// Compute both stances before touching any old handles. Preserve charges for surviving sources.
    pub fn bind(&mut self, snapshot: &Snapshot, output: &mut impl Feedback) -> Result<()> {
        let held = settle(
            &snapshot.stats,
            snapshot
                .effects
                .iter()
                .filter(|b| b.effect.condition.is_some())
                .flat_map(|b| &b.effect.modifiers),
        )?;
        let mut old = core::mem::take(&mut self.effects);
        self.stance.clear();
        self.guard.clear();
        self.hit.clear();
        self.evade.clear();
        self.base = snapshot.stats.clone();
        self.held = held;
        for binding in &snapshot.effects {
            let index = self.effects.len();
            if binding.effect.condition.is_some() {
                self.stance.push(index);
            }
            match binding.effect.trigger {
                Some(Trigger::GuardThenMelee) => {
                    self.guard.push(index);
                    self.hit.push(index);
                }
                Some(Trigger::MeleeHit) => self.hit.push(index),
                Some(Trigger::Evade) => self.evade.push(index),
                Some(Trigger::Guard) => self.guard.push(index),
                None => {}
            }
            if let Some(i) = old.iter().position(|item| item.binding == *binding) {
                self.effects.push(old.swap_remove(i));
            } else {
                let handles = Vec::with_capacity(binding.effect.on_enter.len());
                self.effects.push(Live {
                    binding: binding.clone(),
                    handles,
                    active: false,
                    armed: false,
                });
            }
        }
        for item in &mut old {
            item.end(output, false);
        }
        for item in &mut self.effects {
            if !item.active
                && item
                    .binding
                    .effect
                    .condition
                    .is_none_or(|c| c.active(self.drawn, self.draw_elapsed))
            {
                item.start(output, false);
            }
        }
        Ok(())
    }

    pub fn event(&mut self, event: Event, output: &mut impl Feedback) {
        let indices = match event {
            Event::Draw | Event::Sheathe => {
                let drawn = event == Event::Draw;
                if drawn == self.drawn {
                    return;
                }
                self.drawn = drawn;
                self.draw_elapsed = 0.;
                for &i in &self.stance {
                    if drawn {
                        self.effects[i].start(output, true);
                    } else {
                        self.effects[i].end(output, true);
                    }
                }
                return;
            }
            Event::Guard => &self.guard,
            Event::MeleeHit => &self.hit,
            Event::Evade => &self.evade,
        };
        for &i in indices {
            let live = &mut self.effects[i];
            if !live.active {
                continue;
            }
            let effect = &live.binding.effect;
            if effect.trigger == Some(Trigger::GuardThenMelee) {
                if event == Event::Guard {
                    live.armed = true;
                    continue;
                }
                if !core::mem::take(&mut live.armed) {
                    continue;
                }
            }
            if effect.action.is_none_or(|action| output.perform(action)) {
                for cue in &effect.on_trigger {
                    output.play(cue);
                }
            }
        }
    }

    pub fn reattach(&mut self, output: &mut impl Feedback) {
        for item in &mut self.effects {
            if item.active {
                item.release(output);
                item.start(output, false);
            }
        }
    }

    pub fn clear(&mut self, output: &mut impl Feedback) {
        for item in &mut self.effects {
            item.end(output, false);
        }
        *self = Self::default();
    }
}
