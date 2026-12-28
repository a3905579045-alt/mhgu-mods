//! Newtype series presentation. The caller owns one player per hunter.
#[path = "fx/cue.rs"]
mod cue;
pub use cue::Fx;

#[cfg(target_arch = "arm")]
#[path = "fx/clips.rs"]
mod clips;
#[cfg(target_arch = "arm")]
#[path = "fx/player.rs"]
mod player;
#[cfg(target_arch = "arm")]
pub use player::Player;

#[cfg(not(target_arch = "arm"))]
#[derive(Default, Debug)]
pub struct Player {
    pub sets: Vec<(Fx, u8)>,
    pub plays: Vec<Fx>,
    pub hits: Vec<(Fx, [f32; 3])>,
}

#[cfg(not(target_arch = "arm"))]
impl Player {
    pub fn set(&mut self, effect: Fx, stage: u8) {
        self.sets.push((effect, stage));
    }

    pub fn play(&mut self, effect: Fx) {
        self.plays.push(effect);
    }

    pub fn hit(&mut self, effect: Fx, position: [f32; 3]) {
        self.hits.push((effect, position));
    }

    pub fn cancel_lead(&mut self) {
        self.hits.retain(|(effect, _)| *effect != Fx::Lead);
    }

    pub fn tick(&mut self, _actor: u32, _elapsed: f32) {}

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}
