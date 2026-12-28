use super::*;
use glam::{Quat, Vec2, Vec3};
use mhgu_resource::{arc, model as writer};

#[test]
fn strip_restarts_and_degenerate_connectors() -> Result<()> {
    let strip = [7u16, 8, 9, 10, 10, 11, 12, u16::MAX, 8, 10, 7];
    let bytes: Vec<_> = strip.into_iter().flat_map(u16::to_le_bytes).collect();
    assert_eq!(
        triangles(&bytes, 7, 6)?,
        [0, 1, 2, 2, 1, 3, 3, 4, 5, 1, 3, 0]
    );
    assert!(triangles(&bytes, 8, 6).is_err());
    assert!(triangles(&bytes, 7, 5).is_err());
    Ok(())
}

fn vertex(position: Vec3) -> writer::Vertex {
    writer::Vertex {
        position,
        normal: -Vec3::Z,
        uv: Vec2::new(0.25, -0.5),
        tangent: Vec3::X,
        bitangent: Vec3::Y,
        bones: [1, 0, 2, 3],
        weights: [0.5, 0.25, 0.125, 0.125],
    }
}

fn geometry() -> writer::MeshGroup {
    writer::MeshGroup {
        vertices: [
            Vec3::new(-4., 8., 2.),
            Vec3::new(-4., 8., 10.),
            Vec3::new(4., 8., 10.),
        ]
        .map(vertex)
        .into(),
        strips: [(0, vec![0, 1, 2])].into(),
    }
}

fn world_matrices(model: &Model) -> Vec<Mat4> {
    let mut world = Vec::new();
    for bone in &model.bones {
        let parent = if bone.parent < 0 {
            Mat4::IDENTITY
        } else {
            world[bone.parent as usize]
        };
        world.push(parent * Mat4::from_cols_array(&bone.local));
    }
    world
}

#[test]
fn nonzero_root_and_sparse_bone_ids() -> Result<()> {
    let root = Mat4::from_rotation_translation(Quat::from_rotation_z(0.4), Vec3::Y * 15.4);
    let local = Mat4::from_translation(Vec3::X * 8.);
    let joints = [
        writer::Bone {
            parent: None,
            local: root,
            world: root,
        },
        writer::Bone {
            parent: Some(0),
            local,
            world: root * local,
        },
        writer::Bone {
            parent: Some(1),
            local,
            world: root * local * local,
        },
        writer::Bone {
            parent: None,
            local,
            world: local,
        },
    ];
    let mut layers = writer::SkinLayers::default();
    layers.colors.insert(0, vec![[20, 40, 60, 80]; 3]);
    let mut data = writer::encode_layered_skin(
        &joints,
        &[geometry()],
        &["skin".into()],
        &[2, 9, 10, 1],
        &Default::default(),
        &layers,
    )?;
    // The culling box is not the quantization matrix.
    data[0x50..0x70].fill(0);
    let model = decode(&data)?;
    assert!(model.warnings.is_empty());
    assert_eq!(
        model
            .bones
            .iter()
            .map(|b| (b.id, b.parent))
            .collect::<Vec<_>>(),
        [(2, -1), (9, 0), (10, 1), (1, -1)]
    );
    for (world, bone) in world_matrices(&model).iter().zip(&model.bones) {
        assert!(
            (*world * Mat4::from_cols_array(&bone.inverse_bind)).abs_diff_eq(Mat4::IDENTITY, 1e-4)
        );
    }
    let mesh = &model.meshes[0];
    assert_eq!(mesh.material, "skin");
    assert_eq!(mesh.normals, [0., 0., -1.].repeat(3));
    assert_eq!(mesh.uvs, [0.25, -0.5].repeat(3));
    assert_eq!(mesh.colors, [20, 40, 60, 80].repeat(3));
    assert_eq!(mesh.joints, [1, 0, 2, 3].repeat(3));
    for (i, expected) in geometry().vertices.iter().enumerate() {
        assert!(Vec3::from_slice(&mesh.positions[3 * i..]).abs_diff_eq(expected.position, 1e-4));
        let weights = &mesh.weights[4 * i..4 * i + 4];
        assert!((weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
        assert!(
            weights
                .iter()
                .zip(expected.weights)
                .all(|(a, b)| (a - b).abs() < 4e-5)
        );
    }
    let json = serde_json::to_value(&model)?;
    assert_eq!(
        json["bones"][0]["inverse_bind"].as_array().unwrap().len(),
        16
    );
    assert_eq!(json["meshes"][0]["positions"].as_array().unwrap().len(), 9);
    Ok(())
}

fn particle() -> Result<Vec<u8>> {
    let parts = [
        writer::StaticPart {
            group: 0,
            material: 1,
            strip: &[0, 1, 2],
        },
        writer::StaticPart {
            group: 300,
            material: 0,
            strip: &[2, 1, 0],
        },
    ];
    writer::particle_parts(
        &geometry().vertices,
        &parts,
        &["glow".into(), "ring".into()],
        Some(&[[10, 80, 125, 255]; 3]),
    )
}

#[test]
fn model_particles_have_packed_normals_and_sparse_groups() -> Result<()> {
    let model = decode(&particle()?)?;
    assert!(model.bones.is_empty() && model.warnings.is_empty());
    assert_eq!(model.meshes.len(), 2);
    assert_eq!(model.meshes[0].material, "ring");
    let mesh = &model.meshes[1];
    assert_eq!((mesh.group, mesh.material.as_str()), (300, "glow"));
    assert_eq!(mesh.positions[..3], [-4., 8., 2.]);
    assert!(Vec3::from_slice(&mesh.normals).abs_diff_eq(-Vec3::Z, 0.002));
    assert_eq!(mesh.uvs, [0.25, -0.5].repeat(3));
    assert_eq!(mesh.colors, [10, 80, 125, 255].repeat(3));
    assert!(mesh.weights.is_empty() && mesh.joints.is_empty());
    assert_eq!(mesh.indices, [2, 1, 0]);
    Ok(())
}

#[test]
fn auxiliary_pass_is_not_a_group_number() -> Result<()> {
    let mut raw = particle()?;
    let draw = word(&raw, 0x30) as usize;
    raw[draw..draw + 2].copy_from_slice(&0xe4c0u16.to_le_bytes());
    let normal = draw + DRAW_SIZE;
    raw[normal..normal + 2].copy_from_slice(&0xefffu16.to_le_bytes());
    let binding = (word(&raw, normal + 4) & !0xfff) | 100;
    raw[normal + 4..normal + 8].copy_from_slice(&binding.to_le_bytes());
    let model = decode(&raw)?;
    assert_eq!(model.meshes[0].group, 0);
    assert!(model.meshes[0].auxiliary);
    assert_eq!(model.meshes[1].group, 100);
    assert!(!model.meshes[1].auxiliary);
    Ok(())
}

#[test]
fn shared_stream_omits_unreferenced_vertices_in_source_order() -> Result<()> {
    let mut object = geometry();
    object.vertices.insert(1, vertex(Vec3::ZERO));
    object.strips = [(0, vec![3, 0, 2]), (1, vec![1, 2, 0])].into();
    let data = writer::static_prop(&object, &["first".into(), "second".into()])?;
    let model = decode(&data)?;
    let [first, second] = &model.meshes[..] else {
        panic!("expected two draws")
    };
    assert_eq!(first.indices, [2, 0, 1]);
    assert_eq!(second.indices, [1, 2, 0]);
    assert_eq!(first.positions.len(), 9);
    assert_eq!(first.positions[3..6], [-4., 8., 10.]);
    assert_eq!(second.positions[3..6], [0.; 3]);
    assert!(first.colors.is_empty());
    Ok(())
}

fn single_vertex(key: u32, row: &[u8]) -> Result<(Mesh, Vec<String>)> {
    let mut mesh = Mesh {
        indices: vec![0],
        ..Mesh::default()
    };
    let mut warnings = vec![];
    vertex::decode(
        &mut mesh,
        row,
        key,
        row.len(),
        Mat4::IDENTITY,
        8,
        &mut warnings,
    )?;
    Ok((mesh, warnings))
}

#[test]
fn joint_pairs_are_half_floats_and_swap_with_primary_uv() -> Result<()> {
    for (key, size, joints, uv) in [(0xc31f_201d, 24, 20, 16), (0x1b9a_2021, 40, 16, 20)] {
        let mut row = vec![0; size];
        row[6..8].copy_from_slice(&8192u16.to_le_bytes());
        row[joints..joints + 4].copy_from_slice(&[0, 0x40, 0, 0x46]); // 2, 6
        row[uv..uv + 4].copy_from_slice(&[0, 0x38, 0, 0xbc]); // 0.5, -1
        let (mesh, warnings) = single_vertex(key, &row)?;
        assert!(warnings.is_empty());
        assert_eq!(mesh.uvs, [0.5, -1.]);
        assert_eq!(mesh.joints, [2, 6, 0, 0]);
        assert!((mesh.weights[1] - 0.75).abs() < 1e-4);
        row[joints + 1] = 0x49; // 10, beyond the palette
        assert!(single_vertex(key, &row).is_err());
    }
    Ok(())
}

#[test]
fn eight_weights_keep_strongest_four_including_implicit_last() -> Result<()> {
    let mut row = [0; 36];
    row[6..8].copy_from_slice(&4096u16.to_le_bytes());
    row[12..16].copy_from_slice(&[1, 2, 3, 45]);
    row[16..24].copy_from_slice(&[0, 1, 2, 3, 4, 5, 6, 7]);
    row[28..30].copy_from_slice(&0x3400u16.to_le_bytes()); // 0.25
    let (mesh, warnings) = single_vertex(0xbb42_4027, &row)?;
    assert_eq!(mesh.joints, [7, 5, 4, 0]);
    assert!((mesh.weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
    assert_eq!(warnings.len(), 1);
    row[28..30].copy_from_slice(&0x7e00u16.to_le_bytes());
    assert!(single_vertex(0xbb42_4027, &row).is_err());
    Ok(())
}

#[test]
fn malformed_draw_does_not_discard_its_sibling() -> Result<()> {
    let data = particle()?;
    let draw = word(&data, 0x30) as usize;
    for field in [12, 16, 20, 24, 28] {
        let mut bad = data.clone();
        bad[draw + field..draw + field + 4].fill(0xff);
        let model = decode(&bad)?;
        assert_eq!(model.meshes.len(), 1);
        assert_eq!(model.meshes[0].group, 300);
        assert_eq!(model.warnings.len(), 1);
    }
    let short = decode(&data[..data.len() - 4])?;
    assert_eq!(short.meshes.len(), 1);
    assert_eq!(short.meshes[0].group, 0);
    assert!(!short.warnings.is_empty());
    let mut bad = data.clone();
    let start = word(&bad, 0x34) as usize;
    bad[start..start + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(decode(&bad).is_err());
    assert!(decode(&data[..100]).is_err());
    Ok(())
}

/// The chest and helmet use different compression scales. Overlay their
/// physical palettes by logical ID, as the viewer does for assembled armor.
#[test]
#[ignore = "requires MHGU_ROMFS pointing at a local Switch RomFS"]
fn hunter_008_shared_world_palette() -> Result<()> {
    let romfs = std::env::var_os("MHGU_ROMFS").context("set MHGU_ROMFS")?;
    let dir = std::path::Path::new(&romfs).join("nativeNX/arc/player/com/m/008");
    let mut by_id = [None; 256];
    for piece in ["body", "arm", "helm", "wst", "leg"] {
        let bytes = std::fs::read(dir.join(format!("{piece}.arc")))?;
        let raw = arc::entries(&bytes)?
            .into_iter()
            .find(|e| e.kind == arc::MODEL)
            .context("missing armor part")?
            .unpack()?;
        let model = decode(&raw)?;
        assert!(model.warnings.is_empty() && !model.meshes.is_empty());
        let world = world_matrices(&model);
        match piece {
            "body" => {
                assert_eq!(world.len(), 19);
                assert_eq!((model.bones[8].id, model.bones[8].parent), (2, 7));
                for (bone, &matrix) in model.bones.iter().zip(&world) {
                    by_id[bone.id as usize] = Some(matrix);
                }
            }
            "arm" | "helm" => {
                let root = &model.bones[0];
                assert_eq!((root.id, root.parent), (2, -1));
                assert!((root.local[13] - 15.4).abs() < 1e-4);
            }
            "wst" => assert_eq!(
                model
                    .bones
                    .iter()
                    .filter(|b| b.parent < 0)
                    .map(|b| b.id)
                    .collect::<Vec<_>>(),
                [0, 1]
            ),
            _ => {}
        }
        let mut skin = vec![];
        for (bone, part_world) in model.bones.iter().zip(world) {
            let body_world = by_id[bone.id as usize].context("missing body logical bone")?;
            assert!(part_world.abs_diff_eq(body_world, 1e-4));
            let matrix = body_world * Mat4::from_cols_array(&bone.inverse_bind);
            assert!(matrix.abs_diff_eq(Mat4::IDENTITY, 1e-4));
            skin.push(matrix);
        }
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut max_error = 0f32;
        for mesh in &model.meshes {
            for (i, xyz) in mesh.positions.as_chunks::<3>().0.iter().enumerate() {
                let p = Vec3::from_slice(xyz);
                let mut skinned = Vec3::ZERO;
                for k in 4 * i..4 * i + 4 {
                    skinned += skin[mesh.joints[k] as usize].transform_point3(p) * mesh.weights[k];
                }
                max_error = max_error.max(p.distance(skinned));
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let bounds = |offset: usize| {
            Vec3::from_array([0, 4, 8].map(|i| f32::from_bits(word(&raw, offset + i))))
        };
        assert!(lo.abs_diff_eq(bounds(0x50), 0.01));
        assert!(hi.abs_diff_eq(bounds(0x60), 0.01));
        assert!(max_error < 1e-4);
        eprintln!("{piece}: {lo:.4}..{hi:.4}, max rest displacement {max_error:.7}");
    }
    Ok(())
}
