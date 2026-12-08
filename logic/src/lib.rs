pub mod camera;
pub mod grass;
pub mod terrain;
pub mod types;

use exact_game::*;
pub use types::*;

use crate::camera::{apply_camera_transform, screen_ray, update_camera};
use crate::terrain::build_terrain_model;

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

        let mut glade = GladeState {
            terrain: TerrainField::starter_meadow(),
            tool: Tool::Raise,
            material: MaterialKind::Plaster,
            roof: RoofTint::Terracotta,
            time_of_day: TimeOfDay::GoldenHour,
            terrain_rev: 1,
            structure_rev: 1,
            foliage_rev: 1,
            ..Default::default()
        };
        glade.terrain.paint_path_segment([-5.5, 4.5], [1.2, 1.8], 1.1, false);
        glade.terrain.paint_path_segment([1.2, 1.8], [4.5, -3.8], 1.05, false);
        glade.terrain.recompute_clear_mask(&glade.buildings, &glade.walls);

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

        // Handle HUD commands from Contract (`postMessage`).
        for msg in input.messages() {
            if handle_command(w, msg) {
                hud_dirty = true;
            }
        }

        // Keyboard tool shortcuts.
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
                let buildings = w.resource::<GladeState>().buildings.clone();
                let walls = w.resource::<GladeState>().walls.clone();
                w.resource_mut::<GladeState>()
                    .terrain
                    .recompute_clear_mask(&buildings, &walls);
                hud_dirty = true;
            }
        }
        if input.pressed("cycle_time") {
            let next = w.resource::<GladeState>().time_of_day.next();
            w.resource_mut::<GladeState>().time_of_day = next;
            apply_atmosphere(w, next);
            hud_dirty = true;
        }

        // Camera orbit / pan / zoom.
        update_camera(w, input);

        // Pointer hover & hold-to-sculpt / paint interaction.
        if step_brush(w, input) {
            hud_dirty = true;
        }

        if hud_dirty {
            publish_hud(w);
        }
    }

    fn present(p: &mut Present<'_>, _: &Options) {
        let t = p.tick() as f32 / Self::HZ as f32;
        let gust = 0.85 + 0.25 * math::sin(t * 0.48) * math::cos(t * 0.23);
        let Some(atm) = p.named("atmosphere") else {
            return;
        };
        let (mode, bx, bz, br, active, rev) = {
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
            (
                g.time_of_day.mode_id(),
                bx,
                bz,
                g.tool.brush_radius(),
                active,
                g.terrain_rev,
            )
        };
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
}

fn handle_command(w: &mut World, msg: &str) -> bool {
    let mut parts = msg.split_whitespace();
    let Some(cmd) = parts.next() else {
        return false;
    };
    match cmd {
        "tool" => {
            if let Some(t) = parts.next().and_then(Tool::parse) {
                w.resource_mut::<GladeState>().tool = t;
                return true;
            }
        }
        "material" => {
            if let Some(m) = parts.next().and_then(MaterialKind::parse) {
                w.resource_mut::<GladeState>().material = m;
                return true;
            }
        }
        "roof" => {
            if let Some(r) = parts.next().and_then(RoofTint::parse) {
                w.resource_mut::<GladeState>().roof = r;
                return true;
            }
        }
        "toggle_round" => {
            let mut g = w.resource_mut::<GladeState>();
            g.round_building = !g.round_building;
            return true;
        }
        "time" => {
            let next = match parts.next().and_then(TimeOfDay::parse) {
                Some(explicit) => explicit,
                None => w.resource::<GladeState>().time_of_day.next(),
            };
            w.resource_mut::<GladeState>().time_of_day = next;
            apply_atmosphere(w, next);
            return true;
        }
        "undo" => {
            if w.resource_mut::<GladeState>().undo() {
                let buildings = w.resource::<GladeState>().buildings.clone();
                let walls = w.resource::<GladeState>().walls.clone();
                w.resource_mut::<GladeState>()
                    .terrain
                    .recompute_clear_mask(&buildings, &walls);
                return true;
            }
        }
        "redo" => {
            if w.resource_mut::<GladeState>().redo() {
                let buildings = w.resource::<GladeState>().buildings.clone();
                let walls = w.resource::<GladeState>().walls.clone();
                w.resource_mut::<GladeState>()
                    .terrain
                    .recompute_clear_mask(&buildings, &walls);
                return true;
            }
        }
        "clear" => {
            let mut g = w.resource_mut::<GladeState>();
            g.push_undo();
            g.terrain = TerrainField::flat();
            g.buildings.clear();
            g.walls.clear();
            g.trees.clear();
            g.terrain.recompute_clear_mask(&[], &[]);
            g.terrain_rev += 1;
            g.structure_rev += 1;
            g.foliage_rev += 1;
            return true;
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
                    (Vec3::new(c.target_x, c.target_y, c.target_z), c.yaw, c.pitch, c.distance)
                };
                apply_camera_transform(w, target, yaw, pitch, dist);
                return true;
            }
        }
        "zoom" => {
            if let Some(delta) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                let (target, yaw, pitch, dist) = {
                    let mut c = w.resource_mut::<OrbitCamera>();
                    c.distance = (c.distance + delta).clamp(7.5, 46.0);
                    (Vec3::new(c.target_x, c.target_y, c.target_z), c.yaw, c.pitch, c.distance)
                };
                apply_camera_transform(w, target, yaw, pitch, dist);
                return true;
            }
        }
        _ => {}
    }
    false
}

fn step_brush(w: &mut World, input: &Input) -> bool {
    let dt = w.dt();
    let viewport = input.viewport();
    let orbit_busy = {
        let c = w.resource::<OrbitCamera>();
        c.dragging_orbit || c.two_finger_active
    };

    // Update hover raycast.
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
        return false;
    }

    let mut dirty = false;

    // Handle pointer Down / Up edges.
    for edge in input.pointer_events() {
        match edge.phase {
            PointerPhase::Down => {
                // Ignore if multiple touches are active (two-finger orbit/pinch).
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
                        dirty = true;
                    }
                }
            }
            PointerPhase::Up | PointerPhase::Cancel => {
                let mut g = w.resource_mut::<GladeState>();
                if g.brush.active && g.brush.pointer_id == edge.id {
                    g.brush.active = false;
                    g.brush.target_id = 0;
                    dirty = true;
                }
            }
            PointerPhase::Move => {}
        }
    }

    // Verify contact is still down (survives pauses cleanly).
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
                // Keep vertical Raise/Lower anchored to the press elevation plane so
                // holding still sculpts straight up/down instead of creeping toward the camera.
                let hit_xz = if matches!(tool, Tool::Raise | Tool::Lower) && d.y.abs() > 1e-4 {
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
                    g.brush.hold_s += dt;
                    g.brush.last_xz = curr_xz;
                    let radius = tool.brush_radius();
                    let changed = match tool {
                        Tool::Raise => g.terrain.sculpt(curr_xz[0], curr_xz[1], radius, 2.35, dt),
                        Tool::Lower => g.terrain.sculpt(curr_xz[0], curr_xz[1], radius, -2.35, dt),
                        Tool::Path => g.terrain.paint_path_segment(prev_xz, curr_xz, radius, false),
                        Tool::Erase => g.terrain.paint_path_segment(prev_xz, curr_xz, radius * 1.1, true),
                        _ => false,
                    };
                    if changed {
                        let buildings = g.buildings.clone();
                        let walls = g.walls.clone();
                        g.terrain.recompute_clear_mask(&buildings, &walls);
                        g.terrain_rev += 1;
                        dirty = true;
                    }
                }
            }
        } else {
            w.resource_mut::<GladeState>().brush.active = false;
            dirty = true;
        }
    }

    dirty
}

pub fn apply_atmosphere(w: &mut World, tod: TimeOfDay) {
    let (zenith, horizon, ground, fog_col, fog_density, sun_col, sun_lux, fill_col, fill_lux, exposure, ambient) =
        match tod {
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
