//! Owner-attached SDT strikes from the Vita clip virtuals. Frame is the MOT
//! marker passed in s0 to 81D97044. The asset builder subtracts the initial
//! update from the lifetime passed to 81E17EEC. The HDE expiry is relative to birth.
use crate::port::*;
use mhgu_sdk::monster::context::{AttackChannel, MonsterContext};

struct Swing {
    clip: u16,
    frame: u32,
    attack: (u16, u32),
    flags: u32,
    // Vita mode bit 4 ties the shell to the pose. Mode 8 has no action channel.
    channel: Option<AttackChannel>,
}

impl Swing {
    fn fire(&self, ctx: &mut MonsterContext<'_>, first: u32, previous: f32, now: f32) -> bool {
        let speed = super::clip_speed(self.clip);
        // 817006A6 runs before 81DBAEAA initializes this shell. 816FF410
        // first submits it to 816FE058 one tick later, at age 1 of 1..=N-2.
        let birth = super::tick_start(self.clip, first, self.frame);
        // Mode 8 must survive a clip change between creation and the
        // first eligible collision scan. Mode 4 can use the pose directly.
        let open = if self.channel.is_some() {
            birth + 2. * speed
        } else {
            birth
        };
        if !(previous < open && open <= now) {
            return false;
        }
        let end = birth + (2 * self.attack.1) as f32 * speed;
        // Compare in pose space first. Dividing by 0.9 before this check can
        // leave a tiny positive duration and create a hit at the expiry.
        if now >= end {
            return true;
        }
        let late = (now - birth) / speed;
        if let Some(channel) = self.channel {
            ctx.open_attack_channel_scene_clock(channel, self.attack.0, self.flags, late);
        } else {
            crate::lightning::queue_body(ctx, self.attack.0, birth, speed, late);
        }
        true
    }
}

pub(super) fn tick(ctx: &mut MonsterContext<'_>, clip: u16, first: u32, previous: f32, now: f32) {
    for swing in SWINGS.iter().filter(|s| s.clip == clip && s.frame >= first) {
        swing.fire(ctx, first, previous, now);
    }
}

// Recovery runs outside the EMC sequence. Latch the first crossing even if
// the game skipped the whole window.
pub(crate) fn body_marker(ctx: &mut MonsterContext<'_>, clip: u16, frame: u32, now: f32) -> bool {
    SWINGS
        .iter()
        .find(|s| s.clip == clip && s.frame == frame)
        .is_some_and(|s| s.fire(ctx, 0, -1., now))
}

const fn swing(clip: u16, frame: u32, attack: (u16, u32), flags: u32) -> Swing {
    Swing {
        clip,
        frame,
        attack,
        flags,
        channel: Some(AttackChannel::Primary),
    }
}

const fn timed(clip: u16, frame: u32, attack: (u16, u32)) -> Swing {
    Swing {
        channel: None,
        ..swing(clip, frame, attack, 0)
    }
}

// Family 146's row 4 initializer (82723DBC[4] -> 81E18EE0) adds thunder at
// level three. Row 25 carries its own element in HDE. Other body rows use
// 81E18AF2 and keep their original attribute.
const CHARGED: u32 = 0x40;
const SWINGS: &[Swing] = &[
    swing(8, 8, ATTACK_STEP_FIRST, 0),
    swing(8, 26, ATTACK_STEP_SECOND, 0),
    swing(9, 8, ATTACK_STEP_SECOND, 0),
    swing(9, 26, ATTACK_STEP_FIRST, 0),
    swing(37, 12, ATTACK_STEP_FIRST, 0),
    swing(37, 30, ATTACK_STEP_SECOND, 0),
    swing(38, 12, ATTACK_STEP_SECOND, 0),
    swing(38, 30, ATTACK_STEP_FIRST, 0),
    swing(112, 66, ATTACK_ROAR_112, 0),
    swing(135, 8, ATTACK_RUSH_135, CHARGED),
    swing(136, 2, ATTACK_RUSH_136, CHARGED),
    swing(141, 112, ATTACK_FOLLOWUP_164, CHARGED),
    swing(142, 2, ATTACK_RUSH_142_145, CHARGED),
    swing(144, 112, ATTACK_SLAM_151, CHARGED),
    swing(145, 2, ATTACK_RUSH_142_145, CHARGED),
    swing(150, 64, ATTACK_RUSH_150, CHARGED),
    Swing {
        channel: Some(AttackChannel::Secondary),
        ..swing(150, 114, ATTACK_RUSH_142_145, CHARGED)
    },
    swing(151, 72, ATTACK_SLAM_151, CHARGED),
    swing(153, 8, ATTACK_RUSH_153_175, CHARGED),
    swing(154, 58, ATTACK_FOREBODY, 0),
    swing(155, 76, ATTACK_TAIL_SWEEP, 0),
    swing(156, 74, ATTACK_SLAM_156, CHARGED),
    swing(164, 44, ATTACK_FOLLOWUP_164, CHARGED),
    timed(172, 100, ATTACK_TAIL_AND_LEGS),
    timed(173, 142, ATTACK_BODY_BURST),
    swing(175, 44, ATTACK_RUSH_153_175, CHARGED),
    swing(178, 146, ATTACK_RUSH_178, 0),
    timed(181, 100, ATTACK_TAIL_AND_LEGS),
    swing(183, 130, ATTACK_ROAR_183, 0),
    swing(193, 60, ATTACK_BODY_193, 0),
    timed(195, 116, ATTACK_BODY_BURST),
];
