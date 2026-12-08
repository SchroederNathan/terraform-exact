pub mod architecture;
pub mod camera;
pub mod foliage;
pub mod grass;
pub mod reformation;
pub mod terrain;
pub mod types;

use exact_game::emitter::{Shape, WorldSpace};
use exact_game::*;
pub use types::*;

use crate::architecture::build_structures_model;
use crate::camera::{apply_camera_transform, screen_ray, update_camera};
use crate::foliage::{build_foliage_model, clear_colliding_trees, populate_starter_foliage};
use crate::reformation::{building_signed_dist, reform_glade};
use crate::terrain::{build_terrain_model, dist_to_segment};

pub struct TerraformExact;

impl Game for TerraformExact {
    const ID: &'static str = "terraform-exact";
    const HZ: u32 = 60;
    const ASSETS: &'static [&'static str] = &[
        "stone_albedo.tex",
        "stone_normal.tex",
        "stone_mr.tex",
        "moss_stone_albedo.tex",
        "moss_stone_normal.tex",
        "moss_stone_mr.tex",
        "plaster_albedo.tex",
        "plaster_normal.tex",
        "plaster_mr.tex",
        "brick_albedo.tex",
        "brick_normal.tex",
        "brick_mr.tex",
        "shingle_albedo.tex",
        "shingle_normal.tex",
        "shingle_mr.tex",
        "timber_albedo.tex",
        "timber_normal.tex",
        "timber_mr.tex",
        "cobble_albedo.tex",
        "cobble_normal.tex",
        "cobble_mr.tex",
        "bark_albedo.tex",
        "bark_normal.tex",
        "bark_mr.tex",
        "meadow_albedo.tex",
        "meadow_normal.tex",
        "meadow_mr.tex",
        "foliage_albedo.tex",
        "foliage_normal.tex",
    ];
    type Args = Options;

    fn actions() -> Actions {
        Actions::new()
            .stick("move", Stick::wasd().or_arrows().or_pad(Pad::Left))
            .button("orbit", &["MouseRight"])
            .button("orbit_alt", &["MouseMiddle"])
            .button("orbit_left", &["KeyQ"])
            .button("orbit_right", &["KeyE"])
            .button("zoom_in", &["Equal", "NumpadAdd"])
            .button("zoom_out", &["Minus", "NumpadSubtract"])
            .button("tool_1", &["Digit1"])
            .button("tool_2", &["Digit2"])
            .button("tool_3", &["Digit3"])
            .button("tool_4", &["Digit4"])
            .button("tool_5", &["Digit5"])
            .button("tool_6", &["Digit6"])
            .button("tool_7", &["Digit7"])
            .button("tool_8", &["Digit8"])
            .button("undo", &["KeyZ"])
            .button("cycle_time", &["KeyT"])
    }

    fn restorable(saved: &World) -> Result<(), String> {
        match saved.try_resource::<SaveContract>().map(|c| c.version) {
            Some(SAVE_CONTRACT) => Ok(()),
            found => Err(format!(
                "its save contract is {}; this build reads version {SAVE_CONTRACT}",
                found.map_or("absent".into(), |v| v.to_string())
            )),
        }
    }

    fn register(w: &mut World, _: &std::collections::BTreeMap<&str, Value>) {
        w.register_resource::<SaveContract>()
            .register_resource::<GladeState>()
            .register_resource::<OrbitCamera>()
            .register::<GladeRenderData>();
    }

    fn setup(w: &mut World, args: &Options) {
        w.reseed(if args.seed == 0 { 42 } else { args.seed });
        w.insert_resource(SaveContract {
            version: SAVE_CONTRACT,
        });

        let mut glade = build_starter_glade();
        sync_reformation_counts(&mut glade);
        let init_arch_name = arch_model_name(&glade);
        let init_foliage_name = foliage_model_name(&glade);
        let has_arch = !glade.buildings.is_empty() || !glade.walls.is_empty();

        let cam = OrbitCamera::default();
        w.insert_resource(glade);
        w.insert_resource(cam.clone());

        w.insert_resource(Shadows {
            resolution: 2048,
            distance: 72.0,
            cascades: 3,
            softness: 1.8,
            strength: 0.88,
            ..Shadows::default()
        });
        w.insert_resource(AmbientOcclusion {
            radius: 0.75,
            intensity: 0.65,
            quality: AoQuality::Medium,
        });

        // Presentation carrier entity for render hooks.
        w.spawn_named("atmosphere", Transform::default());

        // Base GPU-displaced terrain grid and dense instanced meadow grass field.
        let terrain_mesh = w
            .generated_model("terrain.model", build_terrain_model())
            .expect("terrain model");
        w.spawn_named("terrain", (Transform::default(), terrain_mesh));
        grass::spawn_grass_field(w);

        // Dynamic reformed structures & lush foliage entities (rendered via Present::cosmetic_model).
        w.spawn_named(
            "structures",
            (
                Transform::default(),
                Mesh::asset(&init_arch_name),
                Visible(has_arch),
            ),
        );
        w.spawn_named(
            "foliage",
            (
                Transform::default(),
                Mesh::asset(&init_foliage_name),
                Visible(true),
            ),
        );

        // Ambient sunlit drifting pollen & petals gently floating across the meadow.
        w.spawn_named(
            "pollen",
            (
                Transform::at(0.0, 2.2, 0.0),
                Ambient,
                Emitter {
                    shape: Shape::Sphere(14.0),
                    rate: 10.0,
                    lifetime: 6.0,
                    speed: 0.42,
                    spread: 1.4,
                    gravity: Vec3::new(0.28, 0.05, 0.16),
                    drag: 0.9,
                    size: [0.055, 0.025],
                    color: [[1.0, 0.96, 0.78, 0.65], [1.0, 0.92, 0.72, 0.0]],
                    additive: true,
                    bound: [-22.0, -1.0, -22.0, 22.0, 10.0, 22.0],
                    ..Emitter::default()
                },
            ),
        );

        // World-space dust & leaf puff bursts when placing, growing, or erasing structures.
        w.spawn_named(
            "build-puff",
            (
                Transform::at(0.0, 1.0, 0.0),
                WorldSpace::default(),
                Emitter {
                    shape: Shape::Sphere(0.55),
                    rate: 0.0,
                    lifetime: 0.75,
                    speed: 1.8,
                    spread: 1.4,
                    gravity: Vec3::new(0.0, 1.4, 0.0),
                    drag: 2.2,
                    size: [0.16, 0.04],
                    color: [[0.96, 0.92, 0.80, 0.72], [0.92, 0.88, 0.78, 0.0]],
                    additive: false,
                    bound: [-26.0, -2.0, -26.0, 26.0, 12.0, 26.0],
                    ..Emitter::default()
                },
            ),
        );

        // Camera & Sun / Fill lights.
        w.spawn_named("camera", (Transform::default(), Camera::default()));
        apply_camera_transform(
            w,
            Vec3::new(cam.target_x, cam.target_y, cam.target_z),
            cam.yaw,
            cam.pitch,
            cam.distance,
        );

        w.spawn_named("sun", (Transform::default(), DirectionalLight::default()));
        w.spawn_named("fill", (Transform::default(), DirectionalLight::default()));

        apply_atmosphere(w, TimeOfDay::GoldenHour);
        publish_hud(w);
    }

    fn paused(args: &Options) -> bool {
        args.paused
    }

    fn tick(w: &mut World, input: &Input, _: &Options) {
        let mut hud_dirty = false;
        let mut struct_dirty = false;

        for msg in input.messages() {
            let (h, s) = handle_command(w, msg);
            hud_dirty |= h;
            struct_dirty |= s;
        }

        let key_tools = [
            ("tool_1", Tool::Building),
            ("tool_2", Tool::Wall),
            ("tool_3", Tool::Fence),
            ("tool_4", Tool::Path),
            ("tool_5", Tool::Raise),
            ("tool_6", Tool::Lower),
            ("tool_7", Tool::Foliage),
            ("tool_8", Tool::Erase),
        ];
        for (action, tool) in key_tools {
            if input.pressed(action) {
                w.resource_mut::<GladeState>().tool = tool;
                hud_dirty = true;
            }
        }
        if input.pressed("undo") {
            let undone = w.resource_mut::<GladeState>().undo();
            if undone {
                reconcile_glade_after_edit(w);
                hud_dirty = true;
                struct_dirty = true;
            }
        }
        if input.pressed("cycle_time") {
            let next = w.resource::<GladeState>().time_of_day.next();
            {
                let mut g = w.resource_mut::<GladeState>();
                g.time_of_day = next;
                g.structure_rev += 1;
            }
            apply_atmosphere(w, next);
            hud_dirty = true;
            struct_dirty = true;
        }

        update_camera(w, input);

        let (brush_hud, brush_struct) = step_brush(w, input);
        hud_dirty |= brush_hud;
        struct_dirty |= brush_struct;

        if struct_dirty {
            sync_structures_entity(w);
        }
        sync_foliage_entity(w);
        if hud_dirty {
            publish_hud(w);
        }
    }

    fn present(p: &mut Present<'_>, _: &Options) {
        let t = p.tick() as f32 / Self::HZ as f32;
        let gust = 0.85 + 0.25 * math::sin(t * 0.48) * math::cos(t * 0.23);

        // Extract immutable snapshot for render hooks & lazy cosmetic architecture/foliage builds.
        let (mode, bx, bz, br, active, rev, arch_name, foliage_name, has_arch) = {
            let Some(g) = p.resource::<GladeState>() else {
                return;
            };
            let (bx, bz) = if g.brush.active {
                (g.brush.last_xz[0], g.brush.last_xz[1])
            } else {
                (g.brush.hover_xz[0], g.brush.hover_xz[1])
            };
            let active = if g.brush.active {
                2.0
            } else if g.brush.hover_valid {
                1.0
            } else {
                0.0
            };
            let has_arch = !g.buildings.is_empty() || !g.walls.is_empty();
            (
                g.time_of_day.mode_id(),
                bx,
                bz,
                g.tool.brush_radius(),
                active,
                g.terrain_rev,
                arch_model_name(&g),
                foliage_model_name(&g),
                has_arch,
            )
        };

        if let Some(atm) = p.named("atmosphere") {
            p.insert(
                atm,
                GladeRenderData {
                    wind_time: t,
                    wind_strength: gust,
                    time_mode: mode,
                    cloud_coverage: 0.56,
                    brush_x: bx,
                    brush_z: bz,
                    brush_radius: br,
                    brush_active: active,
                    terrain_rev: rev,
                },
            );
        }

        let state_clone = p.resource::<GladeState>().map(|r| r.clone());
        if let Some(state) = state_clone {
            if has_arch {
                let _ = p.cosmetic_model(&arch_name, || {
                    let reformed = reform_glade(&state);
                    build_structures_model(&state, &reformed).unwrap_or_else(empty_placeholder_model)
                });
            }
            let _ = p.cosmetic_model(&foliage_name, || {
                build_foliage_model(&state).unwrap_or_else(empty_placeholder_model)
            });
        }
    }
}

fn arch_model_name(g: &GladeState) -> String {
    format!("glade-arch-{}-{}.model", g.structure_rev, g.time_of_day.as_str())
}

fn foliage_model_name(g: &GladeState) -> String {
    format!("glade-foliage-{}-{}.model", g.foliage_rev, g.terrain_rev)
}

fn trigger_build_puff(w: &mut World, x: f32, y: f32, z: f32, count: u32) {
    if let Some(mut t) = w.get_mut::<Transform>("build-puff") {
        t.position = Vec3::new(x, y + 0.35, z);
    }
    if let Some(mut e) = w.get_mut::<Emitter>("build-puff") {
        e.state.burst = e.state.burst.saturating_add(count);
    }
}

fn sync_foliage_entity(w: &mut World) {
    let name = {
        let g = w.resource::<GladeState>();
        foliage_model_name(&g)
    };
    let target = Mesh::asset(&name);
    if let Some(mut mesh) = w.get_mut::<Mesh>("foliage") {
        if *mesh != target {
            *mesh = target;
        }
    }
}

fn empty_placeholder_model() -> asset::Model {
    let mesh = asset::MeshData {
        positions: vec![0.0, -50.0, 0.0, 0.01, -50.0, 0.0, 0.0, -50.0, 0.01],
        normals: vec![0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
        uvs: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
        colors: vec![1.0; 12],
        indices: vec![0, 1, 2],
        bounds: [-0.1, -50.1, -0.1, 0.1, -49.9, 0.1],
        ..Default::default()
    };
    asset::Model {
        bounds: mesh.bounds,
        meshes: vec![mesh],
        materials: vec![asset::MaterialData::default()],
        nodes: vec![asset::Node {
            mesh: Some(0),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn sync_reformation_counts(g: &mut GladeState) {
    let reformed = reform_glade(g);
    g.arch_count = reformed.arch_count;
    g.door_count = reformed.door_count;
    g.turret_count = reformed.turret_count;
}

fn reconcile_glade_after_edit(w: &mut World) {
    let mut g = w.resource_mut::<GladeState>();
    let buildings = g.buildings.clone();
    let walls = g.walls.clone();
    g.terrain.recompute_clear_mask(&buildings, &walls);
    sync_reformation_counts(&mut g);
    g.terrain_rev += 1;
    g.structure_rev += 1;
    g.foliage_rev += 1;
}

fn sync_structures_entity(w: &mut World) {
    let (name, has_arch) = {
        let g = w.resource::<GladeState>();
        (
            arch_model_name(&g),
            !g.buildings.is_empty() || !g.walls.is_empty(),
        )
    };
    if let Some(mut mesh) = w.get_mut::<Mesh>("structures") {
        *mesh = Mesh::asset(&name);
    }
    if let Some(mut vis) = w.get_mut::<Visible>("structures") {
        vis.0 = has_arch;
    }
}

/// Builds the pre-crafted storybook starter glade with a cottage, attached lean-to wing,
/// round mossy turret, winding cobblestone path, vaulted archway, garden fence gate, and pond.
pub fn build_starter_glade() -> GladeState {
    let mut g = GladeState {
        terrain: TerrainField::starter_meadow(),
        tool: Tool::Building,
        material: MaterialKind::Plaster,
        roof: RoofTint::Terracotta,
        time_of_day: TimeOfDay::GoldenHour,
        terrain_rev: 1,
        structure_rev: 1,
        foliage_rev: 1,
        ..Default::default()
    };

    // Winding cobblestone lane leading from the meadow through the stone archway to the cottage door and pond!
    let path_pts: [[f32; 2]; 5] = [
        [-9.2, 6.4],
        [-4.5, 4.2],
        [-0.4, 2.2],
        [2.6, -0.4],
        [5.8, -4.6],
    ];
    for seg in path_pts.windows(2) {
        g.terrain.paint_path_segment(seg[0], seg[1], 1.05, false);
    }
    // Branch path down to the pond edge.
    g.terrain.paint_path_segment([-0.4, 2.2], [2.4, 3.6], 0.85, false);

    // 1. Main two-story storybook half-timbered plaster cottage on the central knoll.
    let id1 = g.alloc_id();
    let h1 = g.terrain.height_at(-2.8, -1.8);
    g.buildings.push(Building {
        id: id1,
        x: -2.8,
        z: -1.8,
        half_w: 2.35,
        half_d: 1.85,
        height: 3.4,
        base_y: h1,
        yaw: 0.14,
        round: false,
        material: MaterialKind::Plaster,
        roof: RoofTint::Terracotta,
        roof_pitch: 0.88,
    });

    // 2. Cozy lower stone side wing attached to the east face -> automatically reforms into a tucked lean-to roof!
    let id2 = g.alloc_id();
    let h2 = g.terrain.height_at(0.45, -1.4);
    g.buildings.push(Building {
        id: id2,
        x: 0.45,
        z: -1.4,
        half_w: 1.45,
        half_d: 1.35,
        height: 2.15,
        base_y: h2,
        yaw: 0.14,
        round: false,
        material: MaterialKind::Brick,
        roof: RoofTint::Slate,
        roof_pitch: 0.85,
    });

    // 3. Tall round mossy watchtower turret tucked at the northwest corner of the cottage!
    let id3 = g.alloc_id();
    let h3 = g.terrain.height_at(-5.15, -3.35);
    g.buildings.push(Building {
        id: id3,
        x: -5.15,
        z: -3.35,
        half_w: 1.35,
        half_d: 1.35,
        height: 4.85,
        base_y: h3,
        yaw: 0.0,
        round: true,
        material: MaterialKind::MossStone,
        roof: RoofTint::Sage,
        roof_pitch: 1.15,
    });

    // 4. Curved medieval stone courtyard wall sweeping across the cobblestone lane -> automatically carves a vaulted Stone Archway!
    let id4 = g.alloc_id();
    g.walls.push(WallChain {
        id: id4,
        points: vec![
            [-6.6, -2.0],
            [-6.4, 1.5],
            [-4.6, 3.8],
            [-2.2, 4.9],
            [0.8, 5.1],
        ],
        height: 2.15,
        material: MaterialKind::Stone,
        is_fence: false,
    });

    // 5. Charming oak garden fence meandering near the pond & crossing the side lane -> automatically sprouts a wooden Garden Arbor Gate!
    let id5 = g.alloc_id();
    g.walls.push(WallChain {
        id: id5,
        points: vec![
            [1.6, 0.9],
            [2.4, 2.8],
            [3.2, 5.2],
            [5.8, 6.8],
        ],
        height: 0.92,
        material: MaterialKind::Plaster,
        is_fence: true,
    });

    let buildings = g.buildings.clone();
    let walls = g.walls.clone();
    g.terrain.recompute_clear_mask(&buildings, &walls);
    populate_starter_foliage(&mut g);
    clear_colliding_trees(&mut g);
    g
}

fn handle_command(w: &mut World, msg: &str) -> (bool, bool) {
    let mut parts = msg.split_whitespace();
    let Some(cmd) = parts.next() else {
        return (false, false);
    };
    match cmd {
        "tool" => {
            if let Some(t) = parts.next().and_then(Tool::parse) {
                w.resource_mut::<GladeState>().tool = t;
                return (true, false);
            }
        }
        "material" => {
            if let Some(m) = parts.next().and_then(MaterialKind::parse) {
                w.resource_mut::<GladeState>().material = m;
                return (true, false);
            }
        }
        "roof" => {
            if let Some(r) = parts.next().and_then(RoofTint::parse) {
                w.resource_mut::<GladeState>().roof = r;
                return (true, false);
            }
        }
        "toggle_round" => {
            let mut g = w.resource_mut::<GladeState>();
            g.round_building = !g.round_building;
            return (true, false);
        }
        "time" => {
            let next = match parts.next().and_then(TimeOfDay::parse) {
                Some(explicit) => explicit,
                None => w.resource::<GladeState>().time_of_day.next(),
            };
            {
                let mut g = w.resource_mut::<GladeState>();
                g.time_of_day = next;
                g.structure_rev += 1;
            }
            apply_atmosphere(w, next);
            return (true, true);
        }
        "undo" => {
            if w.resource_mut::<GladeState>().undo() {
                reconcile_glade_after_edit(w);
                return (true, true);
            }
        }
        "redo" => {
            if w.resource_mut::<GladeState>().redo() {
                reconcile_glade_after_edit(w);
                return (true, true);
            }
        }
        "clear" => {
            {
                let mut g = w.resource_mut::<GladeState>();
                g.push_undo();
                g.terrain = TerrainField::flat();
                g.buildings.clear();
                g.walls.clear();
                g.trees.clear();
            }
            reconcile_glade_after_edit(w);
            return (true, true);
        }
        "starter" => {
            let mut fresh = build_starter_glade();
            let rev_t = w.resource::<GladeState>().terrain_rev + 1;
            let rev_s = w.resource::<GladeState>().structure_rev + 1;
            let rev_f = w.resource::<GladeState>().foliage_rev + 1;
            fresh.terrain_rev = rev_t;
            fresh.structure_rev = rev_s;
            fresh.foliage_rev = rev_f;
            sync_reformation_counts(&mut fresh);
            let tod = fresh.time_of_day;
            {
                let mut g = w.resource_mut::<GladeState>();
                g.push_undo();
                *g = fresh;
            }
            apply_atmosphere(w, tod);
            return (true, true);
        }
        "orbit" => {
            if let (Some(dyaw), Some(dpitch)) = (
                parts.next().and_then(|s| s.parse::<f32>().ok()),
                parts.next().and_then(|s| s.parse::<f32>().ok()),
            ) {
                let (target, yaw, pitch, dist) = {
                    let mut c = w.resource_mut::<OrbitCamera>();
                    c.yaw += dyaw;
                    c.pitch = (c.pitch + dpitch).clamp(0.22, 1.28);
                    (
                        Vec3::new(c.target_x, c.target_y, c.target_z),
                        c.yaw,
                        c.pitch,
                        c.distance,
                    )
                };
                apply_camera_transform(w, target, yaw, pitch, dist);
                return (true, false);
            }
        }
        "zoom" => {
            if let Some(delta) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                let (target, yaw, pitch, dist) = {
                    let mut c = w.resource_mut::<OrbitCamera>();
                    c.distance = (c.distance + delta).clamp(7.5, 46.0);
                    (
                        Vec3::new(c.target_x, c.target_y, c.target_z),
                        c.yaw,
                        c.pitch,
                        c.distance,
                    )
                };
                apply_camera_transform(w, target, yaw, pitch, dist);
                return (true, false);
            }
        }
        _ => {}
    }
    (false, false)
}

fn snap_wall_point(g: &GladeState, pt: [f32; 2], ignore_chain_id: u32) -> [f32; 2] {
    let mut best = pt;
    let mut best_d = 1.15_f32;
    for chain in &g.walls {
        if chain.id == ignore_chain_id {
            continue;
        }
        for endpoint in chain.points.first().into_iter().chain(chain.points.last()) {
            let d = math::hypot(endpoint[0] - pt[0], endpoint[1] - pt[1]);
            if d < best_d {
                best_d = d;
                best = *endpoint;
            }
        }
    }
    best
}

fn step_brush(w: &mut World, input: &Input) -> (bool, bool) {
    let dt = w.dt();
    let viewport = input.viewport();
    let orbit_busy = {
        let c = w.resource::<OrbitCamera>();
        c.dragging_orbit || c.two_finger_active
    };

    let hover_hit = input
        .pointer()
        .and_then(|p| screen_ray(w, viewport, p.position))
        .and_then(|(o, d)| w.resource::<GladeState>().terrain.raycast(o, d));

    {
        let mut g = w.resource_mut::<GladeState>();
        if let Some(hit) = hover_hit {
            g.brush.hover_valid = true;
            g.brush.hover_xz = [hit.x, hit.z];
            g.brush.hover_y = hit.y;
        } else {
            g.brush.hover_valid = false;
        }
    }

    if orbit_busy {
        w.resource_mut::<GladeState>().brush.active = false;
        return (false, false);
    }

    let mut hud_dirty = false;
    let mut struct_dirty = false;
    let mut puff_at: Option<(f32, f32, f32, u32)> = None;

    // Handle pointer Down / Up edges.
    for edge in input.pointer_events() {
        match edge.phase {
            PointerPhase::Down => {
                if input.pointers().iter().filter(|p| p.down).count() > 1 {
                    continue;
                }
                if let Some((o, d)) = screen_ray(w, viewport, edge.position) {
                    let hit = w.resource::<GladeState>().terrain.raycast(o, d);
                    if let Some(hit) = hit {
                        let mut g = w.resource_mut::<GladeState>();
                        g.push_undo();
                        g.brush.active = true;
                        g.brush.pointer_id = edge.id;
                        g.brush.anchor_xz = [hit.x, hit.z];
                        g.brush.anchor_y = hit.y;
                        g.brush.last_xz = [hit.x, hit.z];
                        g.brush.hold_s = 0.0;
                        g.brush.target_id = 0;

                        let active_tool = g.tool;
                        match active_tool {
                            Tool::Building => {
                                // Holding on an existing building raises THAT building and reforms connected neighbors!
                                if let Some(existing_id) = g
                                    .buildings
                                    .iter()
                                    .find(|b| building_signed_dist(b, hit.x, hit.z) < 0.25)
                                    .map(|b| b.id)
                                {
                                    g.brush.target_id = existing_id;
                                } else {
                                    let id = g.alloc_id();
                                    let round = g.round_building;
                                    let mat = g.material;
                                    let roof = g.roof;
                                    // Slightly align yaw with a touching neighbor building for clean masonry fusion!
                                    let align_yaw = g
                                        .buildings
                                        .iter()
                                        .find(|b| building_signed_dist(b, hit.x, hit.z) < 2.3)
                                        .map_or(0.0, |b| b.yaw);
                                    g.buildings.push(Building {
                                        id,
                                        x: hit.x,
                                        z: hit.z,
                                        half_w: if round { 1.35 } else { 1.65 },
                                        half_d: if round { 1.35 } else { 1.45 },
                                        height: 1.05,
                                        base_y: hit.y,
                                        yaw: align_yaw,
                                        round,
                                        material: mat,
                                        roof,
                                        roof_pitch: if round { 1.15 } else { 0.86 },
                                    });
                                    g.brush.target_id = id;
                                    let buildings = g.buildings.clone();
                                    let walls = g.walls.clone();
                                    g.terrain.recompute_clear_mask(&buildings, &walls);
                                    if clear_colliding_trees(&mut g) {
                                        g.foliage_rev += 1;
                                    }
                                    sync_reformation_counts(&mut g);
                                    g.terrain_rev += 1;
                                    g.structure_rev += 1;
                                    puff_at = Some((hit.x, hit.y, hit.z, 10));
                                    struct_dirty = true;
                                }
                            }
                            Tool::Wall | Tool::Fence => {
                                let is_fence = g.tool == Tool::Fence;
                                let id = g.alloc_id();
                                let mat = g.material;
                                let start = snap_wall_point(&g, [hit.x, hit.z], id);
                                g.walls.push(WallChain {
                                    id,
                                    points: vec![start, [start[0] + 0.05, start[1] + 0.05]],
                                    height: if is_fence { 0.78 } else { 1.35 },
                                    material: mat,
                                    is_fence,
                                });
                                g.brush.target_id = id;
                                g.brush.last_xz = start;
                                let buildings = g.buildings.clone();
                                let walls = g.walls.clone();
                                g.terrain.recompute_clear_mask(&buildings, &walls);
                                if clear_colliding_trees(&mut g) {
                                    g.foliage_rev += 1;
                                }
                                sync_reformation_counts(&mut g);
                                g.terrain_rev += 1;
                                g.structure_rev += 1;
                                puff_at = Some((hit.x, hit.y, hit.z, 8));
                                struct_dirty = true;
                            }
                            Tool::Foliage => {
                                if hit.y >= WATER_LEVEL + 0.05 {
                                    let id = g.alloc_id();
                                    g.trees.push(Tree {
                                        id,
                                        x: hit.x,
                                        z: hit.z,
                                        scale: 0.72,
                                        kind: TreeKind::Bush,
                                        seed: id.wrapping_mul(1013) + 29,
                                    });
                                    g.brush.target_id = id;
                                    g.foliage_rev += 1;
                                    puff_at = Some((hit.x, hit.y, hit.z, 8));
                                }
                            }
                            Tool::Erase
                                if erase_at(&mut g, [hit.x, hit.z], Tool::Erase.brush_radius()) =>
                            {
                                puff_at = Some((hit.x, hit.y, hit.z, 12));
                                struct_dirty = true;
                            }
                            _ => {}
                        }
                        hud_dirty = true;
                    }
                }
            }
            PointerPhase::Up | PointerPhase::Cancel => {
                let mut g = w.resource_mut::<GladeState>();
                if g.brush.active && g.brush.pointer_id == edge.id {
                    g.brush.active = false;
                    g.brush.target_id = 0;
                    hud_dirty = true;
                }
            }
            PointerPhase::Move => {}
        }
    }

    let active_pointer_id = {
        let g = w.resource::<GladeState>();
        if g.brush.active {
            Some(g.brush.pointer_id)
        } else {
            None
        }
    };

    if let Some(pid) = active_pointer_id {
        let contact = input.pointers().iter().find(|p| p.id == pid && p.down).copied();
        if let Some(contact) = contact {
            if let Some((o, d)) = screen_ray(w, viewport, contact.position) {
                let (tool, anchor_y) = {
                    let g = w.resource::<GladeState>();
                    (g.tool, g.brush.anchor_y)
                };
                // Anchor vertical sculpt/build plane so holding still grows straight upward/downward cleanly.
                let hit_xz = if matches!(tool, Tool::Raise | Tool::Lower | Tool::Building)
                    && d.y.abs() > 1e-4
                {
                    let t = (anchor_y - o.y) / d.y;
                    if t > 0.0 && t < 140.0 {
                        let p = o + d * t;
                        if p.x.abs() <= WORLD_HALF && p.z.abs() <= WORLD_HALF {
                            Some([p.x, p.z])
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    w.resource::<GladeState>()
                        .terrain
                        .raycast(o, d)
                        .map(|h| [h.x, h.z])
                };

                if let Some(curr_xz) = hit_xz {
                    let mut g = w.resource_mut::<GladeState>();
                    let prev_xz = g.brush.last_xz;
                    let anchor_xz = g.brush.anchor_xz;
                    let target_id = g.brush.target_id;
                    g.brush.hold_s += dt;
                    g.brush.last_xz = curr_xz;
                    let radius = tool.brush_radius();

                    let mut terrain_changed = false;
                    let mut arch_changed = false;

                    match tool {
                        Tool::Building => {
                            if let Some(b) = g.buildings.iter_mut().find(|b| b.id == target_id) {
                                // Hold on land -> smoothly raise the building height upward!
                                let old_h = b.height;
                                b.height = (b.height + 1.85 * dt).clamp(0.95, 7.2);
                                // Dragging horizontally stretches footprint smoothly!
                                let drag_dx = curr_xz[0] - anchor_xz[0];
                                let drag_dz = curr_xz[1] - anchor_xz[1];
                                let drag_dist = math::hypot(drag_dx, drag_dz);
                                if drag_dist > 0.45 {
                                    if b.round {
                                        b.half_w = (1.35 + (drag_dist - 0.45) * 0.48).clamp(1.15, 2.75);
                                        b.half_d = b.half_w;
                                    } else {
                                        let (s, c) = math::sin_cos(-b.yaw);
                                        let lx = (drag_dx * c - drag_dz * s).abs();
                                        let lz = (drag_dx * s + drag_dz * c).abs();
                                        b.half_w = (1.65 + (lx - 0.45).max(0.0) * 0.55).clamp(1.3, 3.4);
                                        b.half_d = (1.45 + (lz - 0.45).max(0.0) * 0.55).clamp(1.2, 3.1);
                                    }
                                }
                                if (b.height - old_h).abs() > 1e-4 || drag_dist > 0.45 {
                                    arch_changed = true;
                                    terrain_changed = true;
                                }
                            }
                        }
                        Tool::Wall | Tool::Fence => {
                            let is_fence = tool == Tool::Fence;
                            let snapped = snap_wall_point(&g, curr_xz, target_id);
                            if let Some(chain) = g.walls.iter_mut().find(|c| c.id == target_id) {
                                let last = *chain.points.last().unwrap_or(&anchor_xz);
                                let move_dist = math::hypot(snapped[0] - last[0], snapped[1] - last[1]);
                                if move_dist >= 0.72 {
                                    chain.points.push(snapped);
                                    arch_changed = true;
                                    terrain_changed = true;
                                } else {
                                    // Holding stationary raises the wall/fence height smoothly!
                                    let max_h = if is_fence { 1.48 } else { 3.85 };
                                    let rate = if is_fence { 0.45 } else { 1.35 };
                                    let old_h = chain.height;
                                    chain.height = (chain.height + rate * dt).min(max_h);
                                    if (chain.height - old_h).abs() > 1e-4 {
                                        arch_changed = true;
                                    }
                                }
                            }
                        }
                        Tool::Path => {
                            if g.terrain.paint_path_segment(prev_xz, curr_xz, radius, false) {
                                terrain_changed = true;
                                // Path retroactively reforms walls into archways, fences into gates, and opens cottage doors!
                                arch_changed = true;
                            }
                        }
                        Tool::Raise => {
                            if g.terrain.sculpt(curr_xz[0], curr_xz[1], radius, 2.35, dt) {
                                terrain_changed = true;
                                // Re-drape walls/fences and extend building foundations live while terraforming!
                                arch_changed = !g.buildings.is_empty() || !g.walls.is_empty();
                            }
                        }
                        Tool::Lower => {
                            if g.terrain.sculpt(curr_xz[0], curr_xz[1], radius, -2.35, dt) {
                                terrain_changed = true;
                                arch_changed = !g.buildings.is_empty() || !g.walls.is_empty();
                            }
                        }
                        Tool::Erase => {
                            if erase_at(&mut g, curr_xz, radius) {
                                terrain_changed = true;
                                arch_changed = true;
                            }
                        }
                        Tool::Foliage => {
                            let hold_s = g.brush.hold_s;
                            let drag_d = math::hypot(curr_xz[0] - anchor_xz[0], curr_xz[1] - anchor_xz[1]);
                            if drag_d > 1.8 {
                                // Dragging scatters new bushes/trees along the stroke with organic spacing.
                                let too_close = g
                                    .trees
                                    .iter()
                                    .any(|t| math::hypot(t.x - curr_xz[0], t.z - curr_xz[1]) < 1.9);
                                let hy = g.terrain.height_at(curr_xz[0], curr_xz[1]);
                                if !too_close && hy >= WATER_LEVEL + 0.08 {
                                    let id = g.alloc_id();
                                    let kind = match id % 4 {
                                        0 => TreeKind::Oak,
                                        1 => TreeKind::Birch,
                                        2 => TreeKind::Cypress,
                                        _ => TreeKind::Bush,
                                    };
                                    g.trees.push(Tree {
                                        id,
                                        x: curr_xz[0],
                                        z: curr_xz[1],
                                        scale: if kind == TreeKind::Bush { 0.88 } else { 1.08 },
                                        kind,
                                        seed: id.wrapping_mul(1013) + 41,
                                    });
                                    g.brush.anchor_xz = curr_xz;
                                    g.brush.target_id = id;
                                    g.foliage_rev += 1;
                                    hud_dirty = true;
                                }
                            } else if let Some(tree) = g.trees.iter_mut().find(|t| t.id == target_id) {
                                // Holding stationary grows the bush smoothly into a full storybook tree!
                                let old_s = tree.scale;
                                let old_k = tree.kind;
                                if hold_s > 0.32 && tree.kind == TreeKind::Bush {
                                    tree.kind = match tree.id % 3 {
                                        0 => TreeKind::Oak,
                                        1 => TreeKind::Birch,
                                        _ => TreeKind::Cypress,
                                    };
                                    tree.scale = 0.75;
                                }
                                tree.scale = (tree.scale + 0.65 * dt).min(1.55);
                                if (tree.scale - old_s).abs() > 0.02 || tree.kind != old_k {
                                    g.foliage_rev += 1;
                                    hud_dirty = true;
                                }
                            }
                        }
                    }

                    if terrain_changed || arch_changed {
                        let buildings = g.buildings.clone();
                        let walls = g.walls.clone();
                        g.terrain.recompute_clear_mask(&buildings, &walls);
                        if arch_changed && clear_colliding_trees(&mut g) {
                            g.foliage_rev += 1;
                        }
                        sync_reformation_counts(&mut g);
                        if terrain_changed {
                            g.terrain_rev += 1;
                        }
                        if arch_changed {
                            g.structure_rev += 1;
                            struct_dirty = true;
                        }
                        hud_dirty = true;
                    }
                }
            }
        } else {
            w.resource_mut::<GladeState>().brush.active = false;
            hud_dirty = true;
        }
    }

    if let Some((px, py, pz, count)) = puff_at {
        trigger_build_puff(w, px, py, pz, count);
    }

    (hud_dirty, struct_dirty)
}

fn erase_at(g: &mut GladeState, pt: [f32; 2], radius: f32) -> bool {
    let mut changed = false;
    let before_b = g.buildings.len();
    g.buildings.retain(|b| building_signed_dist(b, pt[0], pt[1]) > 0.35);
    if g.buildings.len() != before_b {
        changed = true;
    }
    let before_w = g.walls.len();
    g.walls.retain(|c| {
        !c.points
            .windows(2)
            .any(|seg| dist_to_segment(pt, seg[0], seg[1]) < radius * 0.72)
    });
    if g.walls.len() != before_w {
        changed = true;
    }
    let before_t = g.trees.len();
    g.trees.retain(|t| math::hypot(t.x - pt[0], t.z - pt[1]) > radius * 0.95);
    if g.trees.len() != before_t {
        g.foliage_rev += 1;
        changed = true;
    }
    if g.terrain.paint_path_segment(pt, pt, radius * 1.1, true) {
        changed = true;
    }
    if changed {
        let buildings = g.buildings.clone();
        let walls = g.walls.clone();
        g.terrain.recompute_clear_mask(&buildings, &walls);
        sync_reformation_counts(g);
        g.terrain_rev += 1;
        g.structure_rev += 1;
    }
    changed
}

pub fn apply_atmosphere(w: &mut World, tod: TimeOfDay) {
    let (
        zenith,
        horizon,
        ground,
        fog_col,
        fog_density,
        sun_col,
        sun_lux,
        fill_col,
        fill_lux,
        exposure,
        ambient,
    ) = match tod {
        TimeOfDay::Morning => (
            Color::hex("#5d9ee8"),
            Color::hex("#d5ecfa"),
            Color::hex("#6b8c58"),
            Color::hex("#cde4f2"),
            0.0065,
            [1.0, 0.96, 0.88],
            5.4,
            [0.62, 0.78, 1.0],
            1.05,
            1.05,
            0.95,
        ),
        TimeOfDay::GoldenHour => (
            Color::hex("#4f87cc"),
            Color::hex("#f7d5a8"),
            Color::hex("#687b4b"),
            Color::hex("#ebd2b4"),
            0.0072,
            [1.0, 0.83, 0.56],
            5.8,
            [0.52, 0.68, 0.96],
            0.95,
            1.02,
            0.92,
        ),
        TimeOfDay::Sunset => (
            Color::hex("#3b447c"),
            Color::hex("#f39874"),
            Color::hex("#4f4642"),
            Color::hex("#dfa28d"),
            0.0085,
            [1.0, 0.58, 0.34],
            4.8,
            [0.55, 0.45, 0.78],
            0.85,
            1.08,
            0.85,
        ),
        TimeOfDay::Twilight => (
            Color::hex("#182144"),
            Color::hex("#49537e"),
            Color::hex("#222b2e"),
            Color::hex("#363f66"),
            0.0095,
            [0.58, 0.72, 1.0],
            2.1,
            [0.32, 0.38, 0.65],
            0.55,
            1.18,
            0.68,
        ),
    };

    w.insert_resource(Environment {
        zenith: zenith.into(),
        horizon: horizon.into(),
        ground: ground.into(),
        ambient,
        exposure,
        fog: Some(Fog {
            color: Some(fog_col),
            ..Fog::new(fog_density, 0.09)
        }),
        bloom: Some(Bloom {
            threshold: 1.05,
            intensity: 0.22,
            radius: 1.6,
        }),
        ..Environment::default()
    });

    let sun_pos = tod.sun_pos();
    if let Some(mut sun_t) = w.get_mut::<Transform>("sun") {
        *sun_t = Transform::at(sun_pos.x, sun_pos.y, sun_pos.z).looking_at(Vec3::ZERO, Vec3::Y);
    }
    if let Some(mut sun_l) = w.get_mut::<DirectionalLight>("sun") {
        sun_l.color = sun_col;
        sun_l.illuminance = sun_lux;
    }

    let fill_pos = Vec3::new(-sun_pos.x * 0.7, 14.0, -sun_pos.z * 0.7);
    if let Some(mut fill_t) = w.get_mut::<Transform>("fill") {
        *fill_t = Transform::at(fill_pos.x, fill_pos.y, fill_pos.z).looking_at(Vec3::ZERO, Vec3::Y);
    }
    if let Some(mut fill_l) = w.get_mut::<DirectionalLight>("fill") {
        fill_l.color = fill_col;
        fill_l.illuminance = fill_lux;
    }
}

pub fn publish_hud(w: &mut World) {
    let hud = {
        let g = w.resource::<GladeState>();
        let fences = g.walls.iter().filter(|c| c.is_fence).count() as u32;
        let walls = g.walls.iter().filter(|c| !c.is_fence).count() as u32;
        GladeHud {
            tool: g.tool.as_str().into(),
            material: g.material.as_str().into(),
            roof: g.roof.as_str().into(),
            round: g.round_building,
            time_of_day: g.time_of_day.as_str().into(),
            time_label: g.time_of_day.label().into(),
            buildings: g.buildings.len() as u32,
            walls,
            fences,
            trees: g.trees.len() as u32,
            arches: g.arch_count,
            doors: g.door_count,
            can_undo: !g.undo_stack.is_empty(),
            can_redo: !g.redo_stack.is_empty(),
            brush_height: g.brush.hover_y,
            hint: g.tool.hint().into(),
        }
    };
    w.publish("tool", hud.tool);
    w.publish("material", hud.material);
    w.publish("roof", hud.roof);
    w.publish("round", hud.round);
    w.publish("time_of_day", hud.time_of_day);
    w.publish("time_label", hud.time_label);
    w.publish("buildings", hud.buildings);
    w.publish("walls", hud.walls);
    w.publish("fences", hud.fences);
    w.publish("trees", hud.trees);
    w.publish("arches", hud.arches);
    w.publish("doors", hud.doors);
    w.publish("can_undo", hud.can_undo);
    w.publish("can_redo", hud.can_redo);
    w.publish("brush_height", hud.brush_height);
    w.publish("hint", hud.hint);
}
