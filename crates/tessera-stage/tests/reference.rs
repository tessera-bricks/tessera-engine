//! `reference.json` and `reference_textures.json` pin the numbers of the generators (noise, dunes,
//! stones, textures): saved scenes must keep looking the same.
use tessera_stage::lights::directional_shadow_fit;
use tessera_stage::noise::{fbm2, hash2, value_noise, Mulberry32};
use tessera_stage::state::{ModelContext, RocksSpec};
use tessera_stage::terrain::{rock_matrices, terrain_height, terrain_tint, TerrainParams};
use tessera_stage::texture::{dirt_pixels, normals_from_heights};
use serde_json::Value;

fn reference() -> Value {
    serde_json::from_str(include_str!("reference.json")).unwrap()
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} instead of {b}");
}

const DESERT: TerrainParams = TerrainParams { relief: 0.5, scale: 3.5, seed: 1, flat: None, variation: 0.5 };

#[test]
fn hash_and_noise_match_exactly() {
    let o = reference();
    for r in o["hash2"].as_array().unwrap() {
        close(hash2(f(&r[0]) as i32, f(&r[1]) as i32, f(&r[2]) as i32), f(&r[3]), 0.0, "hash2");
    }
    for r in o["valueNoise"].as_array().unwrap() {
        close(value_noise(f(&r[0]), f(&r[1]), f(&r[2]) as i64, f(&r[3]) as i32), f(&r[4]), 1e-12, "valueNoise");
    }
    for r in o["fbm2"].as_array().unwrap() {
        close(fbm2(f(&r[0]), f(&r[1]), f(&r[2]) as i32, 4), f(&r[3]), 1e-12, "fbm2");
    }
    let mut rng = Mulberry32::new(102);
    for v in o["mulberry32"].as_array().unwrap() {
        // serde_json parses floats without exact round-trip: allow the last digit.
        close(rng.next(), f(v), 1e-15, "mulberry32");
    }
}

#[test]
fn terrain_height_and_tint_match() {
    let o = reference();
    for r in o["terrainHeight"].as_array().unwrap() {
        close(terrain_height(f(&r[0]), f(&r[1]), &DESERT), f(&r[2]), 1e-12, "terrainHeight");
    }
    for r in o["terrainTint"].as_array().unwrap() {
        let t = terrain_tint(f(&r[0]), f(&r[1]), 1);
        for k in 0..3 {
            close(t[k], f(&r[2][k]), 1e-12, "terrainTint");
        }
    }
}

#[test]
fn rocks_match() {
    let o = reference();
    let ctx = ModelContext { center: [10.0, -20.0, 30.0], radius: 200.0, ground_y: 5.0 };
    let rocks = RocksSpec { count: Some(70), size: Some(0.09), color: Some(0x8a7560), ..RocksSpec::default() };
    let m = rock_matrices(&rocks, &ctx, &DESERT, 40.0 * 0.95);
    assert_eq!(m.len() as u64, o["rocks"]["count"].as_u64().unwrap());
    let first = o["rocks"]["first"].as_array().unwrap();
    for (i, want) in first.iter().enumerate() {
        close(m[i / 16][i % 16] as f64, f(want), 1e-3, "rock first");
    }
    for (i, want) in o["rocks"]["last"].as_array().unwrap().iter().enumerate() {
        close(m[69][i] as f64, f(want), 1e-3, "rock last");
    }
}

#[test]
fn dirt_texture_and_its_normal_map_match() {
    let o = reference();
    let px = dirt_pixels(256);
    assert_eq!(px.iter().map(|v| *v as u64).sum::<u64>(), o["dirt"]["sum"].as_u64().unwrap());
    for r in o["dirt"]["samples"].as_array().unwrap() {
        assert_eq!(px[r[0].as_u64().unwrap() as usize] as u64, r[1].as_u64().unwrap());
    }
    let nm = normals_from_heights(&px, 256, 1.6);
    assert_eq!(nm.iter().map(|v| *v as u64).sum::<u64>(), o["dirtNormals"]["sum"].as_u64().unwrap());
    for r in o["dirtNormals"]["samples"].as_array().unwrap() {
        assert_eq!(nm[r[0].as_u64().unwrap() as usize] as u64, r[1].as_u64().unwrap());
    }
}

#[test]
fn shadow_fit_matches() {
    let o = reference();
    for (key, az, el) in [("shadowFit", 35.0, 42.0), ("shadowFitLow", 0.0, 2.0)] {
        let fit = directional_shadow_fit(200.0, az, el);
        let w = &o[key];
        close(fit.distance, f(&w["distance"]), 1e-9, key);
        close(fit.half, f(&w["half"]), 1e-9, key);
        close(fit.near, f(&w["near"]), 1e-9, key);
        close(fit.far, f(&w["far"]), 1e-9, key);
        close(fit.length, f(&w["length"]), 1e-9, key);
        for k in 0..3 {
            close(fit.shift[k], f(&w["shift"][k]), 1e-9, key);
        }
    }
}

#[test]
fn the_desert_preset_is_the_arid_scene() {
    // The desert is the scene of `scenes/desert`: an arid canyon with dunes,
    // rocks, waterfalls and a trail, and the settings that go with them.
    use tessera_stage::{preset, GroundShape, LightKind, LightSpec, SkySpec, TerrainStyle};
    let d = preset("desert").unwrap();
    assert_eq!(d.environment_intensity, 0.8);
    let g = d.ground.as_ref().unwrap();
    assert_eq!((g.shape, g.size, g.relief, g.relief_scale, g.variation), (GroundShape::Disc, 45.0, 0.5, 4.5, 0.7));
    assert!(matches!(&g.style, Some(TerrainStyle::Canyon(c)) if c.enabled && c.depth == 12.0));
    assert!(g.horizon && g.fog.is_some() && g.trail.is_some());
    assert_eq!(g.rocks.unwrap().count, Some(70));
    assert!(matches!(d.sky, SkySpec::Clouds(c) if c.coverage == 0.12 && c.sun_elevation == 26.0));
    assert!(matches!(&d.lighting[1], LightSpec { kind: LightKind::Directional { elevation, .. }, cast_shadow: true, .. } if *elevation == 26.0));
    assert_eq!(d.waterfalls.len(), 2);
    for id in ["relief_on", "relief_shape", "cascade_on", "cascade2_on", "trail_on", "trail_start", "sun_az", "sun_el"] {
        assert!(d.params.iter().any(|p| p.id == id), "the desert offers `{id}`");
    }
    assert!(preset("nope").is_none());
}

#[test]
fn the_terrain_mesh_is_well_formed_and_flat_under_the_model() {
    use tessera_stage::{ModelContext, TerrainMesh};
    let ctx = ModelContext { center: [0.0, 0.0, 0.0], radius: 100.0, ground_y: 0.0 };
    let m = TerrainMesh::build(10.0, &ctx, &DESERT, 32, &tessera_stage::terrain::Bake::default());
    assert_eq!(m.positions.len(), 33 * 33);
    assert_eq!(m.indices.len(), 32 * 32 * 6);
    assert!(m.indices.iter().all(|i| (*i as usize) < m.positions.len()));
    // Centre vertex: flat zone, height = ground level - 0.2, normal straight up.
    let c = 16 * 33 + 16;
    assert!((m.positions[c][1] + 0.2).abs() < 1e-4 && m.normals[c][1] > 0.999);
    // Normals are unit and point up; the dunes rise somewhere.
    assert!(m.normals.iter().all(|n| ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) - 1.0).abs() < 1e-3 && n[1] > 0.0));
    assert!(m.positions.iter().any(|p| p[1] > 5.0));
    // Triangles wind counter-clockwise seen from above.
    let (a, b, c2) = (m.positions[m.indices[0] as usize], m.positions[m.indices[1] as usize], m.positions[m.indices[2] as usize]);
    let cross_y = (b[2] - a[2]) * (c2[0] - a[0]) - (b[0] - a[0]) * (c2[2] - a[2]);
    assert!(cross_y > 0.0, "{cross_y}");
}

#[test]
fn the_icosphere_has_unit_vertices_and_the_expected_triangles() {
    let s = tessera_stage::mesh::icosphere(1);
    assert_eq!(s.len(), 80 * 3);
    assert!(s.iter().all(|p| ((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 1.0).abs() < 1e-5));
}

#[test]
fn every_procedural_texture_matches_the_reference() {
    use tessera_stage::texture::pixels;
    use tessera_stage::Procedural;
    let o: Value = serde_json::from_str(include_str!("reference_textures.json")).unwrap();
    for kind in Procedural::ALL {
        let w = &o[kind.name()];
        let size = w["size"].as_u64().unwrap() as usize;
        assert_eq!(size, kind.size());
        let px = pixels(kind, size);
        assert_eq!(px.iter().map(|v| *v as u64).sum::<u64>(), w["sum"].as_u64().unwrap(), "{} checksum", kind.name());
        for r in w["picks"].as_array().unwrap() {
            assert_eq!(px[r[0].as_u64().unwrap() as usize] as u64, r[1].as_u64().unwrap(), "{} texel", kind.name());
        }
    }
}

#[test]
fn the_other_presets_are_as_designed() {
    use tessera_stage::{preset, GroundShape, Procedural, SkySpec};
    let studio = preset("studio").unwrap();
    assert_eq!(studio.lighting.len(), 5);
    assert_eq!(studio.environment_intensity, 0.3);
    let g = studio.ground.unwrap();
    assert_eq!((g.size, g.texture.color, g.texture.roughness, g.texture.procedural), (35.0, 0xdcdee2, 0.55, None));
    // the cyclorama closes all round, on the floor: the camera cannot pass behind it
    assert!(studio.walls[0].arc == 360.0 && studio.walls[0].distance + studio.walls[0].cove <= g.size);
    let show = preset("showroom").unwrap();
    assert!(matches!(show.sky, SkySpec::Gradient { top: 0x15161a, bottom: 0x050506, horizon: 0x24262c }));
    assert_eq!(show.walls.len(), 1);
    // The showroom: a far wall, a mirror floor to the horizon,
    // and spots (the key one casts the shadow).
    assert_eq!((show.walls[0].angle, show.walls[0].texture.procedural), (0.0, Some(Procedural::Grid)));
    assert!(show.walls[0].cove == 0.0 && show.walls[0].distance >= 8.0, "a far wall, no cyclorama");
    let g = show.ground.as_ref().unwrap();
    assert!(g.horizon && g.reflection > 0.5 && g.texture.roughness < 0.3);
    assert!(show.lighting.iter().filter(|l| matches!(l.kind, tessera_stage::LightKind::Spot { .. })).count() >= 4);
    assert!(show.lighting.iter().any(|l| l.cast_shadow));
    let base = preset("baseplate").unwrap();
    let g = base.ground.unwrap();
    assert_eq!((g.shape, g.size, g.texture.procedural, g.texture.tile_size), (GroundShape::Square, 4.0, Some(Procedural::Studs), 20.0));
    // The `sun` lighting is shared with the baseplate.
    assert_eq!(base.lighting.len(), 2);
    assert_eq!(tessera_stage::lighting_preset("none", 0.15, 2.5).unwrap().len(), 0);
    assert!(tessera_stage::lighting_preset("nope", 0.15, 2.5).is_none());
}

#[test]
fn disc_and_wall_meshes_are_well_formed() {
    use tessera_stage::{ModelContext, TerrainMesh, WallSpec};
    let ctx = ModelContext { center: [10.0, 0.0, -20.0], radius: 100.0, ground_y: 5.0 };
    let d = TerrainMesh::disc(800.0, &ctx, 96);
    assert_eq!(d.positions.len(), 97);
    assert_eq!(d.indices.len(), 96 * 3);
    assert!(d.local[1..].iter().all(|l| ((l[0] * l[0] + l[1] * l[1]).sqrt() - 1.0).abs() < 1e-5));
    assert!(d.positions.iter().all(|p| (p[1] - 4.8).abs() < 1e-5));
    // Triangles wind counter-clockwise seen from above.
    let t = |i: usize| d.positions[d.indices[i] as usize];
    let (a, b, c) = (t(0), t(1), t(2));
    assert!((b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]) > 0.0);
    let w = TerrainMesh::wall(&WallSpec { angle: 0.0, width: 10.0, height: 4.0, ..WallSpec::default() }, &ctx);
    assert_eq!(w.positions.len(), 4);
    // 1.3 radii behind the model (toward -z), standing on the ground, 4 radii high, facing +z.
    assert!(w.positions.iter().all(|p| (p[2] - (-20.0 - 130.0)).abs() < 1e-3));
    assert_eq!(w.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min), 5.0);
    assert_eq!(w.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max), 405.0);
    assert!(w.normals.iter().all(|n| *n == [0.0, 0.0, 1.0]));
}

#[test]
fn a_cove_curves_the_wall_into_the_floor_without_a_corner() {
    use tessera_stage::{ModelContext, TerrainMesh, WallSpec};
    let ctx = ModelContext { center: [0.0, 0.0, 0.0], radius: 100.0, ground_y: 0.0 };
    let spec = WallSpec { angle: 0.0, width: 10.0, height: 6.0, distance: 2.0, cove: 1.0, ..WallSpec::default() };
    let m = TerrainMesh::wall(&spec, &ctx);
    // 13 profile points (12 arc steps + the top), two vertices each.
    assert_eq!(m.positions.len(), 14 * 2);
    // It starts on the floor one cove radius in front of the wall (z = -(200 - 100)) with a normal
    // straight up, and ends at the wall (z = -200, y = 600) with a normal toward the model (+z).
    assert!((m.positions[0][2] + 100.0).abs() < 1e-3 && m.positions[0][1].abs() < 1e-3);
    assert!(m.normals[0][1] > 0.999);
    let last = m.positions.len() - 1;
    assert!((m.positions[last][2] + 200.0).abs() < 1e-3 && (m.positions[last][1] - 600.0).abs() < 1e-3);
    assert!(m.normals[last][2] > 0.999 && m.normals[last][1].abs() < 1e-5);
    // Tangent to the floor and to the wall: no jump in the normal between neighbours.
    for pair in m.normals.chunks(2).collect::<Vec<_>>().windows(2) {
        let d = (0..3).map(|k| (pair[0][0][k] - pair[1][0][k]).powi(2)).sum::<f32>().sqrt();
        assert!(d < 0.3, "normals change gradually: {d}");
    }
    // The texture runs along the arc and up the wall: the last row is arc + straight part away.
    let arc = 100.0 * std::f32::consts::FRAC_PI_2;
    assert!((m.uv[last][1] - (arc + 500.0)).abs() < 1e-2);
    // Without a cove it is the flat two-triangle quad as before.
    let flat = TerrainMesh::wall(&WallSpec { cove: 0.0, ..spec }, &ctx);
    assert_eq!((flat.positions.len(), flat.indices.len()), (4, 6));
}

#[test]
fn a_shooting_camera_round_trips_through_an_orbit_pose() {
    use tessera_stage::{ModelContext, ShotCamera, Space};
    let ctx = ModelContext { center: [10.0, 50.0, -20.0], radius: 200.0, ground_y: 0.0 };
    let mut cam = ShotCamera::new("c1", "Front");
    cam.position = [1.0, 0.5, 2.0];
    cam.target = [0.1, 0.2, 0.0];
    let (target, distance, yaw, pitch) = cam.orbit(&ctx);
    // The eye is where the orbit formula puts it.
    let eye = [target[0] + distance * yaw.sin() * pitch.cos(), target[1] + distance * pitch.sin(), target[2] + distance * yaw.cos() * pitch.cos()];
    let (want, _) = cam.world_pose(&ctx);
    assert!((0..3).all(|k| (eye[k] - want[k]).abs() < 1e-6), "{eye:?} vs {want:?}");
    // And setting the pose back gives the same camera (in model radii).
    let mut other = ShotCamera::new("c2", "Copy");
    other.set_orbit(target, distance, yaw, pitch, &ctx);
    assert!((0..3).all(|k| (other.position[k] - cam.position[k]).abs() < 1e-9 && (other.target[k] - cam.target[k]).abs() < 1e-9));
    // A world-space camera ignores the model.
    let mut w = ShotCamera::new("w", "World");
    w.space = Space::World;
    w.position = [0.0, 100.0, 500.0];
    w.target = [0.0, 0.0, 0.0];
    let (t, d, y, p) = w.orbit(&ctx);
    assert!((d - (100.0f64.powi(2) + 500.0f64.powi(2)).sqrt()).abs() < 1e-9 && t == [0.0; 3] && y.abs() < 1e-12 && p > 0.0);
}

#[test]
fn multi_angle_sheets_lay_their_cells_out() {
    use tessera_stage::{file_stem, sheet_cell, sheet_grid, SheetLayout};
    assert_eq!(sheet_grid(1, SheetLayout::Grid), (1, 1));
    assert_eq!(sheet_grid(2, SheetLayout::Grid), (1, 2));
    assert_eq!(sheet_grid(4, SheetLayout::Grid), (2, 2));
    assert_eq!(sheet_grid(5, SheetLayout::Grid), (2, 3));
    assert_eq!(sheet_grid(3, SheetLayout::Row), (1, 3));
    assert_eq!(sheet_grid(3, SheetLayout::Column), (3, 1));
    // Two cameras side by side in a 1000 x 400 image with a 10 px gap: two 495 px cells.
    assert_eq!(sheet_cell((1000, 400), 2, SheetLayout::Grid, 10, 0), (0, 0, 495, 400));
    assert_eq!(sheet_cell((1000, 400), 2, SheetLayout::Grid, 10, 1), (505, 0, 495, 400));
    // 2 x 2: the third is the first of the second row.
    let c = sheet_cell((800, 600), 4, SheetLayout::Grid, 0, 2);
    assert_eq!(c, (0, 300, 400, 300));
    assert_eq!(file_stem("Face avant #1"), "Face-avant--1");
    assert_eq!(file_stem("  "), "camera");
}

#[test]
fn the_film_stage_is_a_mirror_platform_on_a_matt_floor_under_a_lighting_grid() {
    use tessera_stage::{preset, Follow, SkySpec};
    let p = preset("plateau").unwrap();
    // No sky and no wall: black all around.
    assert!(matches!(p.sky, SkySpec::Color(_)) && p.walls.is_empty());
    // A mirror platform, and a matt floor around it that does not reflect.
    let plat = p.platform.as_ref().unwrap();
    assert!(plat.reflection > 0.8 && plat.top.roughness < 0.1 && plat.height > 0.0);
    let floor = p.ground.as_ref().unwrap();
    assert!(floor.horizon && floor.reflection == 0.0 && floor.texture.roughness > 0.8);
    // The lighting grid (bars), the ceiling, and a lamp (body, lens, rod) for every spot.
    let spots: Vec<&str> = p.lighting.iter().filter(|l| matches!(l.kind, tessera_stage::LightKind::Spot { .. })).map(|l| l.id.as_str()).collect();
    assert!(spots.len() >= 4);
    assert!(p.solids.iter().filter(|s| s.id.starts_with("bar-")).count() >= 8 && p.solids.iter().any(|s| s.id == "ceiling"));
    for id in &spots {
        let mine: Vec<_> = p.solids.iter().filter(|s| matches!(&s.follow, Some(Follow::Beam { light, .. } | Follow::Rod { light, .. }) if light == id)).collect();
        assert_eq!(mine.len(), 3, "{id}: body, lens and rod");
        assert!(mine.iter().any(|s| s.emissive > 0.0), "{id} has a lit lens");
    }
    // Exactly one light casts the shadow.
    assert_eq!(p.lighting.iter().filter(|l| l.cast_shadow).count(), 1);
}

#[test]
fn a_lamp_follows_its_light_and_hangs_from_the_grid() {
    use tessera_stage::solids::{solid_matrix, solid_pose};
    use tessera_stage::{preset, Follow, LightKind, ModelContext};
    let ctx = ModelContext { center: [0.0, 50.0, 0.0], radius: 100.0, ground_y: 0.0 };
    let mut p = preset("plateau").unwrap();
    let body = p.solids.iter().find(|s| s.id == "key-lamp").unwrap().clone();
    let lens = p.solids.iter().find(|s| s.id == "key-lens").unwrap().clone();
    let rod = p.solids.iter().find(|s| s.id == "key-rod").unwrap().clone();
    // Key: position (-2.4, 4.6, 2.8) radii from the centre, aimed at (0, 0.3, 0).
    let (pos, dir, size) = solid_pose(&body, &p.lighting, &ctx).unwrap();
    assert!((pos[0] + 240.0).abs() < 1e-6 && (pos[1] - (50.0 + 460.0)).abs() < 1e-6 && (pos[2] - 280.0).abs() < 1e-6);
    assert!(dir[1] < 0.0 && (dir.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-9, "points down at the model: {dir:?}");
    assert_eq!(size, [17.0, 34.0, 17.0]);
    // The lens is 0.17 radii further along the beam.
    let (lp, _, _) = solid_pose(&lens, &p.lighting, &ctx).unwrap();
    let d: f64 = (0..3).map(|k| (lp[k] - pos[k]).powi(2)).sum::<f64>().sqrt();
    assert!((d - 17.0).abs() < 1e-6);
    // The rod goes straight up from the lamp to the bar height (5.5 radii above the centre).
    let (rp, rdir, rsize) = solid_pose(&rod, &p.lighting, &ctx).unwrap();
    assert_eq!(rdir, [0.0, 1.0, 0.0]);
    let top = rp[1] + rsize[1] / 2.0;
    assert!((top - (50.0 + 550.0)).abs() < 1e-6 && (rp[1] - rsize[1] / 2.0 - pos[1]).abs() < 1e-6);
    // Move the light: the lamp moves with it (the matrix follows).
    let before = solid_matrix(&body, &p.lighting, &ctx).unwrap();
    for l in &mut p.lighting {
        if l.id == "key" {
            if let LightKind::Spot { position, .. } = &mut l.kind {
                position[0] += 1.0;
            }
        }
    }
    let after = solid_matrix(&body, &p.lighting, &ctx).unwrap();
    assert!((after[12] - before[12] - 100.0).abs() < 1e-3);
    // A lamp whose light is off or gone is not drawn.
    p.lighting.retain(|l| l.id != "key");
    assert!(solid_matrix(&body, &p.lighting, &ctx).is_none());
    assert!(matches!(body.follow, Some(Follow::Beam { .. })));
}

#[test]
fn solid_meshes_are_closed_unit_shapes_with_unit_normals() {
    use tessera_stage::mesh::solid_mesh;
    use tessera_stage::SolidShape;
    for (shape, tris) in [(SolidShape::Box, 12), (SolidShape::Cylinder, 24 * 4), (SolidShape::Cone, 24 * 2), (SolidShape::Torus, 24 * 12 * 2)] {
        let m = solid_mesh(shape, 24);
        assert_eq!(m.positions.len(), tris * 3, "{shape:?}");
        assert_eq!(m.positions.len(), m.normals.len());
        assert!(m.normals.iter().all(|n| ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-5));
        assert!(m.positions.iter().all(|p| p.iter().all(|v| v.abs() <= 0.5 + 1e-6)));
        // Normals point away from the middle: every vertex normal agrees with its triangle's winding.
        for t in m.positions.chunks(3).zip(m.normals.chunks(3)) {
            let (p, n) = t;
            let e1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let e2 = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let c = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let dot = c[0] * n[0][0] + c[1] * n[0][1] + c[2] * n[0][2];
            assert!(dot >= -1e-6, "{shape:?}: a triangle faces against its normal");
        }
    }
}

#[test]
fn a_platform_side_goes_round_and_up_to_the_top() {
    use tessera_stage::{GroundShape, ModelContext, TerrainMesh};
    let ctx = ModelContext { center: [0.0, 100.0, 0.0], radius: 100.0, ground_y: 0.0 };
    let round = TerrainMesh::platform_side(GroundShape::Disc, 300.0, 12.0, &ctx, 48);
    assert_eq!(round.positions.len(), 49 * 2);
    // Tops at the model's base minus the 0.2 gap, bottoms `height` lower.
    let ys: Vec<f32> = round.positions.iter().map(|p| p[1]).collect();
    assert!(ys.iter().any(|y| (*y + 0.2).abs() < 1e-4) && ys.iter().any(|y| (*y + 12.2).abs() < 1e-4));
    assert!(round.normals.iter().all(|n| n[1] == 0.0 && ((n[0] * n[0] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-5));
    let square = TerrainMesh::platform_side(GroundShape::Square, 300.0, 12.0, &ctx, 4);
    // Four flat sides: 4 quads.
    assert_eq!(square.indices.len(), 4 * 6);
}

/// Each triangle faces the middle of the staging and agrees with the normals of its vertices.
use tessera_stage::{ModelContext as Ctx, TerrainMesh, WallSpec};
fn faces_inward(m: &TerrainMesh, centre: [f32; 3]) {
    for t in m.indices.chunks(3) {
        let p: Vec<[f32; 3]> = t.iter().map(|&i| m.positions[i as usize]).collect();
        let (e1, e2) = ([p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]);
        let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len < 1e-6 {
            continue; // a degenerate triangle (a sharp corner has repeated points)
        }
        let vn = m.normals[t[0] as usize];
        assert!(n[0] * vn[0] + n[1] * vn[1] + n[2] * vn[2] > 0.0, "the winding agrees with the vertex normal: {p:?} {vn:?} {n:?}");
        let to_centre = [centre[0] - p[0][0], 0.0, centre[2] - p[0][2]];
        assert!(vn[0] * to_centre[0] + vn[2] * to_centre[2] > -1e-3, "the surface looks toward the model");
    }
}

#[test]
fn a_circular_backdrop_is_an_arc_round_the_model_and_a_c_has_wings() {
    use tessera_stage::WallShape;
    let ctx = Ctx { center: [0.0, 0.0, 0.0], radius: 100.0, ground_y: 0.0 };
    let circle = WallSpec { shape: WallShape::Circle, arc: 200.0, distance: 3.0, height: 2.0, cove: 0.5, ..WallSpec::default() };
    let m = TerrainMesh::wall(&circle, &ctx);
    // the wall itself (above the cove) stands on the circle of radius distance
    for p in m.positions.iter().filter(|p| p[1] >= 99.0) {
        assert!((p[0].hypot(p[2]) - 300.0).abs() < 0.5, "{p:?}");
    }
    faces_inward(&m, [0.0; 3]);
    let c = WallSpec { shape: WallShape::C, width: 8.0, wing: 3.0, corner: 1.0, distance: 2.0, height: 2.0, cove: 0.5, ..WallSpec::default() };
    let m = TerrainMesh::wall(&c, &ctx);
    let (minx, maxx) = m.positions.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
    assert!((minx + 400.0).abs() < 0.5 && (maxx - 400.0).abs() < 0.5, "as wide as asked: {minx} {maxx}");
    // the wings reach back toward the model: they begin `wing` radii before the wall (2 - 3 = 1 radius behind the centre)
    let near = m.positions.iter().fold(f32::MIN, |a, p| a.max(p[2]));
    assert!((near - 100.0).abs() < 1.0, "the wings end 1 radius past the model's centre: {near}");
    faces_inward(&m, [0.0; 3]);
    faces_inward(&TerrainMesh::wall(&WallSpec { corner: 0.0, ..c.clone() }, &ctx), [0.0; 3]);
    // the sides, and angles between them (a wall can stand anywhere round the model)
    for angle in [90.0, 180.0, 270.0, 45.0, 135.0, 200.0, 315.0] {
        faces_inward(&TerrainMesh::wall(&WallSpec { angle, ..c.clone() }, &ctx), [0.0; 3]);
    }
}

#[test]
fn the_shape_parameters_of_the_stones_default_to_the_reference_and_change_the_stones() {
    let ctx = ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
    let base = RocksSpec { count: Some(30), size: Some(0.1), ..RocksSpec::default() };
    let same = RocksSpec { size_variation: Some(1.0), irregularity: Some(1.0), height: Some(1.0), spin: Some(1.0), tilt: Some(0.0), seed: Some(0), ..base };
    let a = rock_matrices(&base, &ctx, &DESERT, 40.0);
    assert_eq!(a, rock_matrices(&same, &ctx, &DESERT, 40.0), "the defaults are the reference stones");
    let size = |m: &[f32; 16]| (m[0].hypot(m[2]), m[5], m[8].hypot(m[10]));
    // sizes all alike, and round: every stone has the same footprint
    let uniform = rock_matrices(&RocksSpec { size_variation: Some(0.0), irregularity: Some(0.0), ..base }, &ctx, &DESERT, 40.0);
    assert!(uniform.iter().all(|m| (size(m).0 - size(&uniform[0]).0).abs() < 1e-3 && (size(m).0 - size(m).2).abs() < 1e-3), "round and alike");
    assert!(a.iter().any(|m| (size(m).0 - size(&a[0]).0).abs() > 1.0), "by default they differ");
    // flatter stones
    let flat = rock_matrices(&RocksSpec { height: Some(0.5), ..base }, &ctx, &DESERT, 40.0);
    assert!((flat[0][5] / a[0][5] - 0.5).abs() < 1e-4);
    // a heading that is not free: no turn at all
    let aligned = rock_matrices(&RocksSpec { spin: Some(0.0), ..base }, &ctx, &DESERT, 40.0);
    assert!(aligned.iter().all(|m| m[2].abs() < 1e-5 && m[8].abs() < 1e-5), "no yaw: axes aligned");
    // upright by default; leaning stones have their up axis off the vertical, within the limit
    assert!(a.iter().all(|m| m[4].abs() < 1e-6 && m[6].abs() < 1e-6));
    let leaning = rock_matrices(&RocksSpec { tilt: Some(30.0), ..base }, &ctx, &DESERT, 40.0);
    let lean = |m: &[f32; 16]| (m[4].hypot(m[6]) / m[5].hypot(m[4]).hypot(m[6])).asin().to_degrees();
    assert!(leaning.iter().any(|m| lean(m) > 3.0) && leaning.iter().all(|m| lean(m) < 43.0), "leans, not past about the sum of two 30 degree turns");
    // another seed, another arrangement; the same seed, the same one
    let other = rock_matrices(&RocksSpec { seed: Some(7), ..base }, &ctx, &DESERT, 40.0);
    assert_ne!(a[0], other[0]);
    assert_eq!(other, rock_matrices(&RocksSpec { seed: Some(7), ..base }, &ctx, &DESERT, 40.0));
}

#[test]
fn the_top_of_a_platform_has_the_outline_and_the_level_of_its_side() {
    use tessera_stage::GroundShape;
    let ctx = ModelContext { center: [30.0, 0.0, -40.0], radius: 100.0, ground_y: 5.0 };
    for shape in [GroundShape::Disc, GroundShape::Square] {
        let top = TerrainMesh::platform_top(shape, 2.5, &ctx);
        let side = TerrainMesh::platform_side(shape, 2.5 * ctx.radius, 12.0, &ctx, 96);
        let extent = |m: &TerrainMesh, k: usize| m.positions.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[k]), h.max(p[k])));
        for k in [0, 2] {
            let (a, b) = (extent(&top, k), extent(&side, k));
            assert!((a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5, "{shape:?} axis {k}: top {a:?}, side {b:?}");
        }
        // the top lies at the upper edge of the side
        let (ylo, yhi) = extent(&side, 1);
        assert!(top.positions.iter().all(|p| (p[1] - yhi).abs() < 1e-3) && ylo < yhi);
    }
}
