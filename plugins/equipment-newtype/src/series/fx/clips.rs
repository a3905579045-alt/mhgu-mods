//! One PEL per study. The baker and the player share the selector order.
//! Times are 30 Hz frames on the authored tracks, before preview scene offsets.
use Anchor::*;
use core::ffi::CStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Root,
    Chest,
    Back,
    Eye,
    LeftArm,
    RightArm,
    LeftHand,
    RightHand,
    LeftFoot,
    RightFoot,
    Impact,
    Target,
}

impl Anchor {
    // GU 53AAD8 uses the logical ID. -1 selects the model root in 31D92C.
    pub fn joint(self) -> Option<i16> {
        Some(match self {
            Root => -1,
            Chest | Back => 2,
            Eye => 4,
            LeftArm => 7,
            RightArm => 11,
            LeftHand => 8,
            RightHand => 12,
            LeftFoot => 16,
            RightFoot => 19,
            Impact | Target => return None,
        })
    }

    pub fn offset(self) -> Option<[f32; 3]> {
        (self == Eye).then_some([-3.35, 6.1, 11.7])
    }

    pub fn follows_pose(self) -> bool {
        matches!(self, Root | Back | Eye | LeftArm | RightArm)
    }
}

#[derive(Clone, Copy)]
pub struct Clip {
    pub from: u8,
    pub to: u8,
    pub anchors: &'static [Anchor],
}

impl Clip {
    pub fn ticks(self) -> u32 {
        if self.from == self.to {
            // Hold a pose without constantly re-emitting it.
            600
        } else {
            u32::from(self.to - self.from) * 2
        }
    }
}

const fn cut(from: u8, to: u8, anchors: &'static [Anchor]) -> Clip {
    Clip { from, to, anchors }
}

pub struct Track {
    pub path: &'static CStr,
    pub clips: &'static [Clip],
}

const WINDING: &[Anchor] = &[Root, LeftHand, RightHand, LeftFoot, RightFoot];
const WATER: &[Anchor] = &[Chest, Root];
const FISTS: &[Anchor] = &[Chest, LeftHand, RightHand];
const ARMS: &[Anchor] = &[LeftArm, RightArm];
const SPARKS: &[Anchor] = &[LeftArm, LeftHand, RightArm, RightHand];
const ICE: &[Anchor] = &[Root, LeftFoot, RightFoot];

// Sustained effects have an entry followed by a repeatable section. The
// remaining cuts are independent events, never scheduled by the preview.
macro_rules! tracks {
    ($($name:ident $path:literal [$($clip:expr),+ $(,)?])+) => {
        $(pub static $name: Track = Track { path: $path, clips: &[$($clip),+] };)+
        #[cfg(not(target_arch = "arm"))]
        pub static TRACKS: &[&Track] = &[$(&$name),+];
    };
}

tracks! {
    WIND cr"effect\nt_armor\wind" [
        cut(0, 12, WINDING), cut(12, 90, WINDING), cut(90, 114, WINDING)
    ]
    SCALES cr"effect\nt_armor\scales" [
        cut(0, 24, &[Chest]), cut(24, 75, &[Chest]), cut(75, 120, &[Chest])
    ]
    DRAGON cr"effect\nt_armor\dragon" [
        cut(0, 20, &[Chest]), cut(20, 92, &[Chest]), cut(92, 115, &[Chest])
    ]
    SHIELD cr"effect\nt_armor\shield" [
        cut(0, 24, &[Chest]), cut(24, 60, &[Chest]), cut(60, 112, &[Chest])
    ]
    BUBBLE cr"effect\nt_armor\bubble" [
        cut(0, 23, &[Root]), cut(23, 60, &[Root]), cut(60, 72, &[Root]), cut(65, 118, &[Target])
    ]
    THUNDER cr"effect\nt_armor\thunder" [cut(0, 47, &[Target]), cut(47, 78, &[Target])]
    TEMPEST cr"effect\nt_armor\tempest" [
        cut(0, 24, WATER), cut(24, 80, WATER), cut(80, 116, WATER)
    ]
    KIRIN cr"effect\nt_armor\kirin" [
        cut(0, 15, SPARKS), cut(15, 105, SPARKS), cut(105, 110, SPARKS)
    ]
    FURY cr"effect\nt_armor\fury" [
        cut(0, 21, FISTS), cut(21, 91, FISTS), cut(91, 120, FISTS)
    ]
    HAZE cr"effect\nt_armor\haze" [
        cut(0, 38, &[Root]), cut(38, 90, &[Root]), cut(90, 120, &[Root])
    ]
    CHARGE cr"effect\nt_armor\charge" [cut(0, 15, SPARKS), cut(15, 109, ARMS)]
    CINDER cr"effect\nt_armor\cinder" [
        cut(0, 12, ARMS), cut(12, 98, ARMS), cut(98, 110, ARMS), cut(0, 29, &[Impact])
    ]
    RAGE cr"effect\nt_armor\rage" [
        cut(0, 16, &[Chest]), cut(16, 28, &[Chest]),
        cut(28, 44, &[Chest]), cut(44, 56, &[Chest]),
        cut(56, 97, &[Chest]), cut(72, 86, &[Chest])
    ]
    FEATHER cr"effect\nt_armor\feather" [
        cut(0, 19, &[Back]), cut(19, 19, &[Back]), cut(0, 5, ARMS), cut(5, 21, ARMS),
        cut(19, 30, &[Back]), cut(0, 30, &[Impact]), cut(21, 30, ARMS)
    ]
    FROST cr"effect\nt_armor\frost" [cut(0, 67, ICE), cut(67, 86, ICE), cut(86, 120, ICE)]
    GILT cr"effect\nt_armor\gilt" [cut(18, 57, &[Chest])]
    GUST cr"effect\nt_armor\gust" [cut(8, 30, &[Root])]
    SNOW cr"effect\nt_armor\snow" [cut(5, 31, &[Root]), cut(73, 88, &[Target])]
    GOLD cr"effect\nt_armor\gold" [cut(22, 71, &[LeftHand, RightHand])]
    BLAST cr"effect\nt_armor\blast" [cut(60, 84, &[Target])]
    HUNGER cr"effect\nt_armor\hunger" [cut(24, 48, &[Chest])]
    GUARD cr"effect\nt_armor\guard" [cut(30, 49, &[Chest])]
    QUAKE cr"effect\nt_armor\quake" [cut(60, 78, &[Target])]
    HONE cr"effect\nt_armor\hone" [cut(0, 17, &[LeftHand, RightHand])]
    GLARE cr"effect\nt_armor\glare" [cut(11, 22, &[Eye]), cut(37, 48, &[Eye]), cut(63, 74, &[Eye])]
    CHAIN cr"effect\nt_armor\chain" [cut(32, 46, &[LeftHand])]
}
