//! Cut two preview motions from the local hunter bank. Only the preview
//! directory receives the resulting clips. No HTS, skill or damage events.
use super::*;
use glam::{Quat, Vec4};
use mhgu_resource::lmt::{Track, Usage, Writer};
use mhgu_viewer::motion;

fn blend(a: Vec4, b: Vec4, t: f32, rotation: bool) -> Vec4 {
    if rotation {
        Vec4::from(Quat::from_vec4(a).slerp(Quat::from_vec4(b), t))
    } else {
        a.lerp(b, t)
    }
}

fn pose(track: &motion::Track, frame: f32) -> Vec4 {
    let rotation = track.channel == 0;
    let values = &track.values;
    let at = |i| {
        if rotation {
            Vec4::from_slice(&values[i * 4..])
        } else {
            Vec3::from_slice(&values[i * 3..]).extend(0.)
        }
    };
    let n = track.times.partition_point(|&f| f <= frame);
    if n == 0 || n == track.times.len() {
        return at(n.saturating_sub(1));
    }
    let a = track.times[n - 1];
    blend(
        at(n - 1),
        at(n),
        (frame - a) / (track.times[n] - a),
        rotation,
    )
}

pub(super) fn cuts(romfs: &Path) -> Result<arc::Asset> {
    let src = fs::read(romfs.join("nativeNX/arc/player/quest/w07.arc"))?;
    let bank = arc::entries(&src)?
        .into_iter()
        .find(|e| e.kind == arc::MOTION && e.name == r"player\mot\w07\w07")
        .context("未找到太刀动作")?
        .unpack()?;
    let mut out = Writer::new(3)?;
    for (slot, first, next) in [(1, 115, 101), (2, 12, 104)] {
        let slash = motion::decode(&bank, next)?;
        let lead = motion::decode(&bank, first)?;
        let mut tracks = Vec::new();
        for tr in slash.tracks.iter().filter(|t| t.bone != 255) {
            let other = lead
                .tracks
                .iter()
                .find(|t| t.bone == tr.bone && t.channel == tr.channel)
                .context("太刀动作骨骼通道不匹配")?;
            let usage = match tr.channel {
                0 => Usage::Rotation,
                1 => Usage::Translation,
                2 => Usage::Scale,
                _ => anyhow::bail!("意外的猎人通道"),
            };
            let samples = (0..120)
                .map(|frame| {
                    let f = frame as f32;
                    if first == 115 {
                        // Slot 115 ends in the raised pose of slot 101 at frame
                        // 46. Continue from 47 so the chop lands on frame 65.
                        if frame < 51 {
                            pose(other, (f - 18.).max(0.))
                        } else {
                            pose(tr, f - 4.)
                        }
                    } else {
                        // Recover from the dodge before the counter connects at 74.
                        let t = smooth((f - 23.) / 10.);
                        blend(
                            pose(other, 28. + 1.55 * f),
                            pose(tr, f - 23.),
                            t,
                            tr.channel == 0,
                        )
                    }
                })
                .collect();
            tracks.push(Track {
                bone: tr.bone,
                usage,
                samples,
            });
        }
        out.clip(slot, 120, &tracks)?;
    }
    Ok(arc::Asset {
        name: r"preview\armor\counter".into(),
        kind: arc::MOTION,
        data: out.finish(),
    })
}
