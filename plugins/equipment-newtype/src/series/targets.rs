//! 宝缠 and 独眼 follow spawns across roster moves and changes of controller.
use alloc::vec::Vec;
#[cfg(test)]
mod tests;
use mhgu_sdk::{entity::MonsterSpawn, monster::MonsterKind};

#[derive(Default)]
pub(super) struct Targets {
    history: Vec<History>,
    frame: u32,
    stacks: u8,
}

#[derive(Default)]
struct History {
    spawn: MonsterSpawn,
    local: Option<(u32, u8)>,
    stages: Stages,
    anger: u8,
    credited: bool,
}

#[derive(Clone, Copy, Default)]
struct Stages {
    stagger: [u8; 8],
    cut: [u8; 8],
}

impl Stages {
    fn advance(&mut self, current: Self) -> u16 {
        // Either channel can arrive late. Keep independent high-water marks
        // even for a part with both a stagger break and a cut.
        let mut count = 0;
        for (previous, stages) in [
            (&mut self.stagger, current.stagger),
            (&mut self.cut, current.cut),
        ] {
            for (old, new) in previous.iter_mut().zip(stages) {
                count += u16::from(new.saturating_sub(*old));
                *old = (*old).max(new);
            }
        }
        count
    }
}

#[derive(Default)]
struct Changes {
    drops: u16,
    gilt: u8,
    glare: Option<u8>,
}

impl Changes {
    fn present(&self, fx: &mut super::fx::Player) {
        for _ in 0..self.gilt {
            fx.play(super::Fx::Gilt);
        }
        if let Some(layer) = self.glare {
            fx.play(super::Fx::Glare(layer));
        }
    }
}

impl Targets {
    pub(super) fn stacks(&self) -> u8 {
        self.stacks
    }

    pub(super) fn anger(&self, spawn: MonsterSpawn) -> u8 {
        self.history
            .iter()
            .find(|h| h.spawn == spawn)
            .map_or(0, |h| h.anger)
    }

    fn begin_frame(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }

    fn observe(
        &mut self,
        spawn: MonsterSpawn,
        local_area: Option<u8>,
        stages: Option<Stages>,
        enraged: bool,
        detected: bool,
    ) -> Changes {
        let mut changes = Changes::default();
        if spawn.set_id == u16::MAX || !MonsterKind::new(spawn.kind).is_valid_large() {
            return changes;
        }
        let index = match self.history.iter().position(|h| h.spawn == spawn) {
            Some(i) => i,
            None if local_area.is_none() => return changes,
            None => {
                self.history.push(History {
                    spawn,
                    ..History::default()
                });
                self.history.len() - 1
            }
        };
        let h = &mut self.history[index];
        if let Some(stages) = stages {
            // A first sighting, area change or gap only establishes the baseline.
            let continuous =
                local_area.is_some_and(|area| h.local == Some((self.frame.wrapping_sub(1), area)));
            h.local = local_area.map(|area| (self.frame, area));
            let new = h.stages.advance(stages);
            if continuous {
                changes.drops = new;
            }
            changes.gilt = changes.drops.min(u16::from(3 - self.stacks)) as u8;
            self.stacks += changes.gilt;
        }
        // Only an observed end of rage arms another credit, even across areas.
        if !enraged {
            h.credited = false;
        } else if local_area.is_some() && detected && !h.credited && h.anger < 3 {
            h.credited = true;
            h.anger += 1;
            changes.glare = Some(h.anger);
        }
        changes
    }

    #[cfg(all(target_arch = "arm", target_endian = "little"))]
    pub(super) fn tick(
        &mut self,
        actor: u32,
        slot: u8,
        treasure: bool,
        eye: bool,
        fx: &mut super::fx::Player,
    ) {
        use mhgu_sdk::{combat::collision::hurt::HurtScene, hunter::Hunter, scene::Scene};

        if !treasure && !eye {
            return;
        }
        self.begin_frame();
        if actor == 0 || slot >= 4 {
            return;
        }
        let Some(Scene::Quest(quest)) = Scene::current() else {
            return;
        };
        // A remote hunter can observe rage but cannot place a local drop.
        let Some(hunter) = (unsafe { Hunter::from_raw(actor) }) else {
            return;
        };
        let area = hunter.area();
        for monster in quest.monsters() {
            let spawn = monster.spawn();
            let local = area != u8::MAX && monster.area() == area;
            let stages = if treasure && monster.kind().is_valid_large() {
                monster.stagger_break_stages().map(|stagger| Stages {
                    stagger,
                    cut: monster.parts().map(|p| p.break_stage),
                })
            } else {
                None
            };
            let changes = self.observe(
                spawn,
                local.then_some(area),
                stages,
                eye && monster.is_enraged(),
                eye && monster.detected_hunters() & (1 << slot) != 0,
            );
            changes.present(fx);
            // Credit the stage once even when GU's pickup pool is full.
            if changes.drops != 0
                && let Some(scene) = (unsafe { HurtScene::from_raw(actor) })
                && let Some(target) = scene.find_spawn(spawn)
            {
                for _ in 0..changes.drops {
                    target.drop_bonus_material(monster.position());
                }
            }
        }
    }
}
