use exact_game::math;

use crate::terrain::dist_to_segment;
use crate::types::{Building, GladeState, MaterialKind, TerrainField, WATER_LEVEL};

/// One face (North=+Z, South=-Z, East=+X, West=-X) of a rectangular building after contextual reformation.
#[derive(Clone, Debug, Default)]
pub struct ReformedFace {
    /// Local outward normal (unrotated): 0=+Z, 1=-Z, 2=+X, 3=-X.
    pub face_idx: usize,
    /// Highest height along this face obstructed by a touching/overlapping neighbor building or wall.
    pub obstructed_to_y: f32,
    /// True if completely buried inside a taller/equal neighbor building.
    pub fully_buried: bool,
    /// True if a taller neighbor touches this face (triggers lean-to roof tuck).
    pub touches_taller_neighbor: bool,
    /// True if a cobblestone path runs up to this unobstructed exterior face (adds oak door + lantern).
    pub has_path_door: bool,
    /// True if a stone wall terminates against this face (adds buttress).
    pub wall_buttress: bool,
}

#[derive(Clone, Debug)]
pub struct ReformedBuilding {
    pub src: Building,
    /// Ground elevation of main floor level.
    pub floor_y: f32,
    /// Lowest terrain elevation around the footprint minus foundation bury margin.
    pub plinth_bottom_y: f32,
    /// Four reformed rectangular faces (+Z, -Z, +X, -X) or 6 radial sectors for round turrets.
    pub faces: Vec<ReformedFace>,
    /// If `Some(face_idx)`, a taller building touches this side, so the roof reforms into a lean-to tucked against it.
    pub lean_to_face: Option<usize>,
    /// True if a stone chimney should sprout from the roof ridge.
    pub has_chimney: bool,
}

#[derive(Clone, Debug)]
pub struct WallSpan {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub ya: f32,
    pub yb: f32,
    pub height: f32,
    pub material: MaterialKind,
    pub is_fence: bool,
}

#[derive(Clone, Debug)]
pub struct Archway {
    pub x: f32,
    pub z: f32,
    pub y: f32,
    pub yaw: f32,
    pub height: f32,
    pub span: f32,
    pub material: MaterialKind,
    pub is_fence_gate: bool,
}

#[derive(Clone, Debug)]
pub struct BastionPost {
    pub x: f32,
    pub z: f32,
    pub y: f32,
    pub height: f32,
    pub radius: f32,
    pub material: MaterialKind,
    pub is_fence: bool,
    pub lantern: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ReformedGlade {
    pub buildings: Vec<ReformedBuilding>,
    pub wall_spans: Vec<WallSpan>,
    pub arches: Vec<Archway>,
    pub posts: Vec<BastionPost>,
    pub door_count: u32,
    pub arch_count: u32,
    pub turret_count: u32,
}

/// Pure deterministic Tiny Glade contextual reformation pass.
/// Computes adapted foundations, tucked lean-to roofs, shifted windows, path-facing doors,
/// terrain-draped wall/fence spans, path-crossing vaulted archways/gates, and corner bastions.
pub fn reform_glade(state: &GladeState) -> ReformedGlade {
    let mut out = ReformedGlade::default();
    let terrain = &state.terrain;

    // 1. Resolve building floor heights & deep hill-hugging plinth foundations.
    let mut b_floors = Vec::with_capacity(state.buildings.len());
    for b in &state.buildings {
        let ch = terrain.height_at(b.x, b.z);
        let (min_h, max_h) = building_footprint_heights(terrain, b);
        // Main floor sits naturally on the hilltop/slope, never submerged underwater.
        let floor_y = (ch * 0.65 + max_h * 0.35).max(WATER_LEVEL + 0.12);
        let plinth_bottom_y = min_h.min(WATER_LEVEL - 0.5) - 1.35;
        b_floors.push((floor_y, plinth_bottom_y));
    }

    // 2. Analyze every building's faces against neighboring buildings, walls, and cobblestone paths.
    for (i, b) in state.buildings.iter().enumerate() {
        let (floor_y, plinth_bottom_y) = b_floors[i];
        let top_y = floor_y + b.height;
        let face_count = if b.round { 6 } else { 4 };
        let mut faces = Vec::with_capacity(face_count);
        let mut lean_to_face: Option<usize> = None;
        let mut best_taller_diff = 0.45_f32;
        let mut door_assigned = false;

        for f in 0..face_count {
            let (out_x, out_z, probe_x, probe_z, path_probe_x, path_probe_z) =
                face_probe_points(b, f, face_count);

            let mut obstructed_to_y = floor_y;
            let mut touches_taller = false;

            for (j, other) in state.buildings.iter().enumerate() {
                if i == j {
                    continue;
                }
                let (other_floor, _) = b_floors[j];
                let other_top = other_floor + other.height;
                let signed = building_signed_dist(other, probe_x, probe_z);
                if signed < 0.42 {
                    obstructed_to_y = obstructed_to_y.max(other_top + 0.22);
                    if other_top > top_y + 0.45 && !other.round {
                        touches_taller = true;
                        let diff = other_top - top_y;
                        if !b.round && diff > best_taller_diff {
                            best_taller_diff = diff;
                            lean_to_face = Some(f);
                        }
                    }
                }
            }

            // Check if a stone wall joins against this face.
            let mut wall_buttress = false;
            for chain in &state.walls {
                if chain.is_fence {
                    continue;
                }
                for seg in chain.points.windows(2) {
                    if dist_to_segment([probe_x, probe_z], seg[0], seg[1]) < 0.85 {
                        wall_buttress = true;
                        let wy = terrain.height_at(probe_x, probe_z) + chain.height;
                        obstructed_to_y = obstructed_to_y.max(wy + 0.15);
                    }
                }
            }

            let fully_buried = obstructed_to_y >= top_y - 0.55;
            let path_strength = terrain
                .path_at(path_probe_x, path_probe_z)
                .max(terrain.path_at(out_x, out_z));
            let has_path_door = !fully_buried
                && !door_assigned
                && obstructed_to_y <= floor_y + 0.45
                && path_strength > 0.24
                && terrain.height_at(path_probe_x, path_probe_z) > WATER_LEVEL + 0.05;
            if has_path_door {
                door_assigned = true;
                out.door_count += 1;
            }

            faces.push(ReformedFace {
                face_idx: f,
                obstructed_to_y,
                fully_buried,
                touches_taller_neighbor: touches_taller,
                has_path_door,
                wall_buttress,
            });
        }

        // If no path touches the cottage yet, give standalone cottages a cozy default front door on +Z (if unobstructed).
        if !door_assigned {
            if let Some(front) = faces.iter_mut().find(|f| !f.fully_buried && f.obstructed_to_y <= floor_y + 0.45) {
                front.has_path_door = true;
                out.door_count += 1;
            }
        }

        let has_chimney = !b.round && (b.height >= 2.1 || lean_to_face.is_some());
        out.buildings.push(ReformedBuilding {
            src: b.clone(),
            floor_y,
            plinth_bottom_y,
            faces,
            lean_to_face,
            has_chimney,
        });
    }

    // 3. Drape walls & fences over terrain, split for path archways/gates, and place corner bastions.
    let mut junction_points: Vec<([f32; 2], f32, MaterialKind, bool)> = Vec::new();

    for chain in &state.walls {
        if chain.points.len() < 2 {
            continue;
        }
        let step_len = if chain.is_fence { 1.05 } else { 0.92 };
        let mut resampled: Vec<[f32; 2]> = Vec::new();
        for seg in chain.points.windows(2) {
            let dx = seg[1][0] - seg[0][0];
            let dz = seg[1][1] - seg[0][1];
            let dist = math::hypot(dx, dz);
            if dist < 0.08 {
                continue;
            }
            let steps = (math::ceil(dist / step_len) as usize).max(1);
            for s in 0..steps {
                let t = s as f32 / steps as f32;
                resampled.push([seg[0][0] + dx * t, seg[0][1] + dz * t]);
            }
        }
        if let Some(&last) = chain.points.last() {
            resampled.push(last);
        }
        if resampled.len() < 2 {
            continue;
        }

        // Record endpoints & sharp bends for corner bastion turrets / fence posts.
        if let Some(&first) = resampled.first() {
            if !inside_any_building(&state.buildings, first[0], first[1]) {
                junction_points.push((first, chain.height, chain.material, chain.is_fence));
            }
        }
        if let Some(&last) = resampled.last() {
            if !inside_any_building(&state.buildings, last[0], last[1]) {
                junction_points.push((last, chain.height, chain.material, chain.is_fence));
            }
        }
        for w in chain.points.windows(3) {
            let v1x = w[1][0] - w[0][0];
            let v1z = w[1][1] - w[0][1];
            let v2x = w[2][0] - w[1][0];
            let v2z = w[2][1] - w[1][1];
            let l1 = math::hypot(v1x, v1z).max(1e-4);
            let l2 = math::hypot(v2x, v2z).max(1e-4);
            let dot = ((v1x * v2x + v1z * v2z) / (l1 * l2)).clamp(-1.0, 1.0);
            if dot < 0.78 && !inside_any_building(&state.buildings, w[1][0], w[1][1]) {
                junction_points.push((w[1], chain.height, chain.material, chain.is_fence));
            }
        }

        // Track consecutive path-crossing spans to coalesce each crossing into one clean Archway / Garden Gate.
        let mut idx = 0usize;
        while idx + 1 < resampled.len() {
            let a = resampled[idx];
            let b = resampled[idx + 1];
            let mx = 0.5 * (a[0] + b[0]);
            let mz = 0.5 * (a[1] + b[1]);

            // Trim spans that lie completely inside a building so walls fuse cleanly into facades.
            if inside_any_building(&state.buildings, mx, mz) {
                idx += 1;
                continue;
            }

            // Detect cobblestone path crossing -> automatically carve Vaulted Stone Archway or Garden Gate!
            if terrain.path_at(mx, mz) > 0.30 {
                let start_pt = a;
                let mut end_idx = idx + 1;
                while end_idx + 1 < resampled.len() {
                    let nx = 0.5 * (resampled[end_idx][0] + resampled[end_idx + 1][0]);
                    let nz = 0.5 * (resampled[end_idx][1] + resampled[end_idx + 1][1]);
                    let span_so_far = math::hypot(
                        resampled[end_idx + 1][0] - start_pt[0],
                        resampled[end_idx + 1][1] - start_pt[1],
                    );
                    if terrain.path_at(nx, nz) > 0.25 && span_so_far <= 2.9 {
                        end_idx += 1;
                    } else {
                        break;
                    }
                }
                let end_pt = resampled[end_idx];
                let ax = 0.5 * (start_pt[0] + end_pt[0]);
                let az = 0.5 * (start_pt[1] + end_pt[1]);
                let span = math::hypot(end_pt[0] - start_pt[0], end_pt[1] - start_pt[1]).clamp(1.25, 2.8);
                let yaw = math::atan2(end_pt[0] - start_pt[0], end_pt[1] - start_pt[1]);
                let ay = terrain.height_at(ax, az).max(WATER_LEVEL + 0.04);
                out.arches.push(Archway {
                    x: ax,
                    z: az,
                    y: ay,
                    yaw,
                    height: chain.height.max(if chain.is_fence { 1.85 } else { 2.4 }),
                    span,
                    material: chain.material,
                    is_fence_gate: chain.is_fence,
                });
                out.arch_count += 1;
                idx = end_idx;
                continue;
            }

            let ya = terrain.height_at(a[0], a[1]).max(WATER_LEVEL - 0.15);
            let yb = terrain.height_at(b[0], b[1]).max(WATER_LEVEL - 0.15);
            out.wall_spans.push(WallSpan {
                a,
                b,
                ya,
                yb,
                height: chain.height,
                material: chain.material,
                is_fence: chain.is_fence,
            });
            idx += 1;
        }
    }

    // Deduplicate nearby junction points into unified corner bastion towers / oak finial posts.
    for (pt, h, mat, is_fence) in junction_points {
        let mut merged = false;
        for existing in &mut out.posts {
            if existing.is_fence == is_fence
                && math::hypot(existing.x - pt[0], existing.z - pt[1]) < 1.05
            {
                existing.height = existing.height.max(h + if is_fence { 0.15 } else { 0.35 });
                existing.lantern = true;
                merged = true;
                break;
            }
        }
        if !merged {
            let y = terrain.height_at(pt[0], pt[1]).max(WATER_LEVEL - 0.15);
            out.posts.push(BastionPost {
                x: pt[0],
                z: pt[1],
                y,
                height: h + if is_fence { 0.14 } else { 0.36 },
                radius: if is_fence { 0.14 } else { 0.52 },
                material: mat,
                is_fence,
                lantern: !is_fence || h > 1.05,
            });
            if !is_fence {
                out.turret_count += 1;
            }
        }
    }

    out
}

pub fn building_signed_dist(b: &Building, wx: f32, wz: f32) -> f32 {
    let dx = wx - b.x;
    let dz = wz - b.z;
    let (s, c) = math::sin_cos(-b.yaw);
    let lx = dx * c - dz * s;
    let lz = dx * s + dz * c;
    if b.round {
        math::hypot(lx, lz) - b.half_w
    } else {
        (lx.abs() - b.half_w).max(lz.abs() - b.half_d)
    }
}

pub fn inside_any_building(buildings: &[Building], wx: f32, wz: f32) -> bool {
    buildings
        .iter()
        .any(|b| building_signed_dist(b, wx, wz) < -0.12)
}

fn building_footprint_heights(terrain: &TerrainField, b: &Building) -> (f32, f32) {
    let mut min_h = terrain.height_at(b.x, b.z);
    let mut max_h = min_h;
    let (s, c) = math::sin_cos(b.yaw);
    let corners = [
        (-b.half_w, -b.half_d),
        (b.half_w, -b.half_d),
        (-b.half_w, b.half_d),
        (b.half_w, b.half_d),
        (0.0, b.half_d),
        (0.0, -b.half_d),
        (b.half_w, 0.0),
        (-b.half_w, 0.0),
    ];
    for (lx, lz) in corners {
        let wx = b.x + lx * c - lz * s;
        let wz = b.z + lx * s + lz * c;
        let h = terrain.height_at(wx, wz);
        min_h = min_h.min(h);
        max_h = max_h.max(h);
    }
    (min_h, max_h)
}

fn face_probe_points(b: &Building, f: usize, face_count: usize) -> (f32, f32, f32, f32, f32, f32) {
    let (s, c) = math::sin_cos(b.yaw);
    let (nx, nz, dist) = if b.round {
        let ang = (f as f32 / face_count as f32) * std::f32::consts::TAU;
        let (sa, ca) = math::sin_cos(ang);
        (sa, ca, b.half_w)
    } else {
        match f {
            0 => (0.0, 1.0, b.half_d),
            1 => (0.0, -1.0, b.half_d),
            2 => (1.0, 0.0, b.half_w),
            _ => (-1.0, 0.0, b.half_w),
        }
    };
    let rx = nx * c - nz * s;
    let rz = nx * s + nz * c;
    let out_x = b.x + rx * (dist + 0.15);
    let out_z = b.z + rz * (dist + 0.15);
    let probe_x = b.x + rx * (dist + 0.28);
    let probe_z = b.z + rz * (dist + 0.28);
    let path_x = b.x + rx * (dist + 1.05);
    let path_z = b.z + rz * (dist + 1.05);
    (out_x, out_z, probe_x, probe_z, path_x, path_z)
}
