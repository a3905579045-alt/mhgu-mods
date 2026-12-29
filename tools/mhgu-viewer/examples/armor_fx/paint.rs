//! Original particle surfaces. UV (0,0) is the upper left. RGB is straight,
//! since both the preview and GU multiply by source alpha during blending.
use super::*;
use mhgu_resource::{model, mrl, tex};

// U 顺着水流、刃脊或羽轴，V 横跨截面。相邻条带共用边界采样。
pub(super) fn grid(n: u32, rows: u32, point: impl Fn(f32, f32) -> Vec3) -> Vec<Vec<(Vec3, Vec2)>> {
    (0..rows)
        .map(|j| {
            let mut strip = Vec::with_capacity(2 * (n + 1) as usize);
            for i in 0..=n {
                for k in [j, j + 1] {
                    let (u, v) = (i as f32 / n as f32, k as f32 / rows as f32);
                    strip.push((point(u, v), vec2(u, v)));
                }
            }
            strip
        })
        .collect()
}

pub(super) fn ridge(x: f32, width: f32) -> f32 {
    1.0 - smooth(x.abs() / width)
}

pub(super) fn rgba(color: Vec3, opacity: f32) -> [f32; 4] {
    let c = color.clamp(Vec3::ZERO, Vec3::ONE);
    [c.x, c.y, c.z, opacity.clamp(0.0, 1.0)]
}

pub(super) fn radial(angle: f32) -> Vec3 {
    vec3(angle.sin(), 0.0, angle.cos())
}

pub(super) fn card(f: u32, p: Vec3, spin: f32, size: Vec2, color: u32, alpha: f32) -> Key {
    key(f, p, Vec3::Z * spin, size.extend(1.0), color, alpha)
}

pub(super) fn spot(frame: u32, pos: Vec3, size: f32, rgb: u32, alpha: f32) -> Key {
    key(frame, pos, Vec3::ZERO, Vec3::splat(size), rgb, alpha)
}

pub(super) struct Surface {
    mesh: model::MeshGroup,
    rgba: Vec<u8>,
}

impl Fx {
    pub(super) fn mesh(
        &mut self,
        name: &str,
        strips: Vec<Vec<(Vec3, Vec2)>>,
        pixel: impl Fn(f32, f32) -> [f32; 4],
    ) {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for strip in strips {
            assert!(strip.len() >= 3);
            if !indices.is_empty() {
                indices.push(u16::MAX);
            }
            for (position, uv) in strip {
                assert!(
                    position.is_finite() && uv.is_finite() && vertices.len() < u16::MAX as usize
                );
                indices.push(vertices.len() as u16);
                vertices.push(model::Vertex {
                    position,
                    uv,
                    normal: Vec3::Z,
                    tangent: Vec3::X,
                    bitangent: Vec3::NEG_Y,
                    bones: [0; 4],
                    weights: [1., 0., 0., 0.],
                });
            }
        }
        let mesh = model::MeshGroup {
            vertices,
            strips: [(0, indices)].into(),
        };
        let n = self.texture_size;
        let mut rgba = Vec::with_capacity((n * n * 4) as usize);
        for y in 0..n {
            for x in 0..n {
                let color = pixel((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                assert!(
                    color.into_iter().all(f32::is_finite),
                    "{name}: invalid texel ({x}, {y})"
                );
                rgba.extend(color.map(unorm));
            }
        }
        assert!(
            self.shapes
                .insert(name.to_owned(), Surface { mesh, rgba })
                .is_none(),
            "duplicate mesh {name}"
        );
    }

    pub(super) fn sprite(&mut self, name: &str, pixel: impl Fn(f32, f32) -> [f32; 4]) {
        let quad = [Vec2::ZERO, Vec2::Y, Vec2::X, Vec2::ONE]
            .into_iter()
            .map(|uv| (vec3(uv.x - 0.5, 0.5 - uv.y, 0.), uv))
            .collect();
        self.mesh(name, vec![quad], pixel);
    }
}

impl Surface {
    pub(super) fn write(&self, path: &str, size: u32, assets: &mut Vec<arc::Asset>) -> Result<()> {
        let mat = mrl::EffectMaterial {
            name: "fx",
            atlas: path.to_owned(),
            wrap: false,
            cull: mrl::EffectCull::None,
            color: [1.; 4],
            emission: [0.; 3],
        };
        for (kind, data) in [
            (
                arc::MODEL,
                model::particle_mesh(&self.mesh, &[mat.name.into()], None)?,
            ),
            (arc::MATERIAL, mrl::encode_effects(&[mat])?),
            (arc::TEXTURE, tex::rgba8(size, size, &self.rgba)?),
        ] {
            assets.push(arc::Asset {
                name: path.into(),
                kind,
                data,
            });
        }
        Ok(())
    }
}

fn noise(p: Vec2) -> f32 {
    let cell = p.floor().as_ivec2();
    let t = (p - p.floor()).to_array().map(smooth);
    let sample = |x, y| {
        rand(
            ((cell.x + x) as u32).wrapping_mul(127773) ^ ((cell.y + y) as u32).wrapping_mul(741103),
        )
    };
    let row = |y| sample(0, y) * (1. - t[0]) + sample(1, y) * t[0];
    row(0) * (1. - t[1]) + row(1) * t[1]
}

pub(super) fn common(size: u32) -> Fx {
    let mut fx = Fx::new(size);
    let point = |u, v| vec2(2. * u - 1., 2. * v - 1.);
    let white = |a| [1., 1., 1., a];
    fx.sprite("glow", |u, v| {
        let r = point(u, v).length_squared();
        white(0.62 * (-5. * r).exp() + 0.38 * (-33. * r).exp())
    });
    fx.sprite("ring", |u, v| {
        let d = (point(u, v).length() - 0.82).abs();
        white(0.73 * (-2900. * d * d).exp() + 0.27 * (-25. * d).exp())
    });
    fx.sprite("spark", |u, v| {
        let p = point(u, v).abs();
        let arm = |d: f32, t: f32| (-d * 44.).exp() * (1. - t).powi(2);
        white(arm(p.x, p.y) + arm(p.y, p.x) + 0.52 * (-6. * p.length()).exp())
    });
    fx.sprite("fleck", |u, v| {
        let p = point(u, v).abs();
        white(smooth((1. - p.x * 1.5 - p.y) * 2.6))
    });
    fx.sprite("mist", |u, v| {
        let p = point(u, v);
        let mut q = p * 3. + vec2(8., 19.);
        let mut density = 0.;
        for i in 0..6 {
            density += noise(q) * 0.54_f32.powi(i + 1);
            q = vec2(q.x * 1.65 + q.y * 1.28, -q.x * 1.28 + q.y * 1.65);
        }
        white(smooth(density * 1.7 - 0.33) * (1. - smooth(p.length())))
    });
    fx
}
