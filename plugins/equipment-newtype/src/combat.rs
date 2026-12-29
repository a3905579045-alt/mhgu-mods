//! Bind content callbacks once per actor. The game owns action execution and model lifetimes.
use alloc::{string::String, vec::Vec};
use core::ffi::CStr;
use equipment_newtype_api as api;
use equipment_newtype_core::{
    battle::{Action, Battle, Cue, Event, Feedback, Kind},
    content::Catalog,
    loadout::Snapshot,
    stat::Stat,
};
use mhgu_sdk::equipment_session as host;

struct Template {
    name: String,
    kind: Kind,
    play: extern "C" fn(u32) -> u32,
    stop: extern "C" fn(u32, u32),
}

#[derive(Default)]
struct Output {
    actor: u32,
    templates: Vec<Template>,
    handles: Vec<Option<(usize, u32)>>,
    restore: u16,
}

impl Feedback for Output {
    fn play(&mut self, cue: &Cue) -> Option<u32> {
        let index = cue.binding?;
        let template = self.templates.get(index)?;
        let handle = (template.play)(self.actor);
        if handle == 0 || template.kind == Kind::Sfx {
            return None;
        }
        let slot = self.handles.iter().position(Option::is_none)?;
        self.handles[slot] = Some((index, handle));
        Some(slot as u32)
    }
    fn stop(&mut self, key: u32) {
        if let Some((index, handle)) = self.handles.get_mut(key as usize).and_then(Option::take) {
            (self.templates[index].stop)(self.actor, handle);
        }
    }
    fn perform(&mut self, action: Action) -> bool {
        let Action::RestoreSharpness(n) = action else {
            return false;
        };
        self.restore = self.restore.saturating_add(n);
        n > 0
    }
}

#[derive(Default)]
pub struct Combat {
    battle: Battle,
    output: Output,
    notices: crate::skills::notices::Notices,
}

impl Combat {
    pub unsafe fn register(&mut self, desc: *const api::Presentation) -> bool {
        if desc.is_null() || unsafe { (*desc).size } < size_of::<api::Presentation>() as u32 {
            return false;
        }
        let desc = unsafe { &*desc };
        if desc.id.is_null() {
            return false;
        }
        let Ok(name) = unsafe { CStr::from_ptr(desc.id) }.to_str() else {
            return false;
        };
        if !name.contains(':') {
            return false;
        }
        let kind = match desc.kind {
            api::VFX => Kind::Vfx,
            api::SFX => Kind::Sfx,
            api::MATERIAL => Kind::Material,
            api::MOTION => Kind::Motion,
            api::LOOP => Kind::Loop,
            _ => return false,
        };
        if let Some(old) = self.output.templates.iter().find(|t| t.name == name) {
            return old.kind == kind
                && core::ptr::fn_addr_eq(old.play, desc.play)
                && core::ptr::fn_addr_eq(old.stop, desc.stop);
        }
        self.output.templates.push(Template {
            name: name.into(),
            kind,
            play: desc.play,
            stop: desc.stop,
        });
        true
    }

    fn enter(&mut self, actor: u32, snapshot: &Snapshot) -> bool {
        self.battle.clear(&mut self.output);
        self.output.actor = actor;
        let mut prepared = snapshot.clone();
        let mut handles = 0;
        for binding in &mut prepared.effects {
            let effect = &mut binding.effect;
            handles += effect.on_enter.len();
            for cue in effect
                .on_enter
                .iter_mut()
                .chain(&mut effect.on_exit)
                .chain(&mut effect.on_trigger)
            {
                cue.binding = self
                    .output
                    .templates
                    .iter()
                    .position(|t| t.kind == cue.kind && t.name == cue.id);
            }
        }
        self.output.handles.resize(handles, None);
        self.battle.bind(&prepared, &mut self.output).is_ok()
    }

    pub fn dispatch(
        &mut self,
        kind: u32,
        actor: u32,
        reply: &mut host::BattleReply,
        snapshot: &Snapshot,
        catalog: &Catalog,
    ) -> bool {
        if kind == host::ENTER {
            self.notices.clear();
            self.notices.enabled = crate::skills::notices::enabled(snapshot);
            reply.ticking = self.notices.enabled;
            crate::series::enter(snapshot);
            return self.enter(actor, snapshot);
        }
        if self.output.actor != actor {
            return false;
        }
        let event = match kind {
            host::LEAVE => {
                crate::series::leave();
                self.notices.clear();
                self.battle.clear(&mut self.output);
                self.output.actor = 0;
                return true;
            }
            host::DRAW if !self.battle.is_drawn() => Event::Draw,
            host::SHEATHE if self.battle.is_drawn() => Event::Sheathe,
            host::TICK => {
                self.notices.tick(actor, reply.elapsed, snapshot, catalog);
                self.battle.advance(reply.elapsed, &mut self.output);
                reply.ticking = self.notices.enabled || self.battle.ticking();
                reply.element_damage_bonus = self.battle.element_damage_bonus();
                return true;
            }
            host::GUARD => Event::Guard,
            host::MELEE => Event::MeleeHit,
            _ => return false,
        };
        if matches!(event, Event::Draw | Event::Sheathe) {
            crate::series::stance(matches!(event, Event::Draw));
        }
        self.output.restore = 0;
        self.battle.event(event, &mut self.output);
        reply.restore_sharpness = self.output.restore;
        if matches!(event, Event::Draw | Event::Sheathe) {
            reply.ticking = self.notices.enabled || self.battle.ticking();
            reply.element_damage_bonus = self.battle.element_damage_bonus();
            reply.update_stats = self.battle.changes_panel();
            if !reply.update_stats {
                return true;
            }
            // GU replaces both amounts even when a stance only changes attack.
            if let Some(offhand) = &snapshot.weapon.offhand {
                reply.amounts[1] = offhand.amount;
            }
            for (stat, &n) in self.battle.stats() {
                let dest = match stat {
                    Stat::Attack => &mut reply.attack,
                    Stat::Affinity => &mut reply.affinity,
                    Stat::Defense => &mut reply.defense,
                    Stat::Element(_) | Stat::Ailment(_) => &mut reply.amounts[0],
                    _ => continue,
                };
                *dest = n.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            }
        }
        true
    }
}
