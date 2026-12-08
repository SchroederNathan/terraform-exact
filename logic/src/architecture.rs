//! Procedural PBR storybook architecture mesh builder for buildings, gable/lean-to/conical roofs,
//! stone foundations, timber framing, glowing mullioned windows, arched doors, chimneys, flower boxes,
//! creeping ivy, terrain-draped stone walls, vaulted archways, corner bastions, and wooden fences.

use exact_game::asset::{MaterialData, MeshData, Model, Node};
use exact_game::{math, Vec3};

use crate::reformation::{Archway, BastionPost, ReformedBuilding, ReformedGlade, WallSpan};
use crate::types::{GladeState, MaterialKind, RoofTint};

const MAT_STONE: usize = 0;
const MAT_PLASTER: usize = 1;
const MAT_BRICK: usize = 2;
const MAT_MOSS_STONE: usize = 3;
const MAT_TIMBER: usize = 4;
const MAT_ROOF_TERRACOTTA: usize = 5;
const MAT_ROOF_SLATE: usize = 6;
const MAT_ROOF_SAGE: usize = 7;
const MAT_ROOF_HONEY: usize = 8;
const MAT_COBBLE: usize = 9;
const MAT_GLOW: usize = 10;
const MAT_IVY: usize = 11;
const MAT_COUNT: usize = 12;

fn mat_for_kind(k: MaterialKind) -> usize {
    match k {
        MaterialKind::Stone => MAT_STONE,
        MaterialKind::Plaster => MAT_PLASTER,
        MaterialKind::Brick => MAT_BRICK,
        MaterialKind::MossStone => MAT_MOSS_STONE,
    }
}

fn mat_for_roof(r: RoofTint) -> usize {
    match r {
        RoofTint::Terracotta => MAT_ROOF_TERRACOTTA,
        RoofTint::Slate => MAT_ROOF_SLATE,
        RoofTint::Sage => MAT_ROOF_SAGE,
        RoofTint::Honey => MAT_ROOF_HONEY,
    }
}

#[derive(Default)]
struct SubMesh {
    positions: Vec<f32>,
    normals: Vec<f32>,
    uvs: Vec<f32>,
    colors: Vec<f32>,
    indices: Vec<u32>,
    min: [f32; 3],
    max: [f32; 3],
    has_verts: bool,
}

impl SubMesh {
    fn push_vert(&mut self, p: Vec3, n: Vec3, uv: [f32; 2], c: [f32; 4]) -> u32 {
        let idx = (self.positions.len() / 3) as u32;
        self.positions.extend_from_slice(&[p.x, p.y, p.z]);
        self.normals.extend_from_slice(&[n.x, n.y, n.z]);
        self.uvs.extend_from_slice(&uv);
        self.colors.extend_from_slice(&c);
        if !self.has_verts {
            self.min = [p.x, p.y, p.z];
            self.max = [p.x, p.y, p.z];
            self.has_verts = true;
        } else {
            self.min[0] = self.min[0].min(p.x);
            self.min[1] = self.min[1].min(p.y);
            self.min[2] = self.min[2].min(p.z);
            self.max[0] = self.max[0].max(p.x);
            self.max[1] = self.max[1].max(p.y);
            self.max[2] = self.max[2].max(p.z);
        }
        idx
    }

    /// Adds a counter-clockwise quad `[v0, v1, v2, v3]`; if `require_up` is true, flips winding if normal points down.
    fn push_quad_oriented(
        &mut self,
        pts: [Vec3; 4],
        uv_scale: f32,
        c_bot: [f32; 4],
        c_top: [f32; 4],
        require_up: bool,
    ) {
        let [v0, v1, v2, v3] = pts;
        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let mut n = e1.cross(e2).normalize_or_zero();
        if n.length_squared() < 1e-6 {
            return;
        }
        let flip = require_up && n.y < 0.0;
        if flip {
            n = -n;
        }
        let w = e1.length() * uv_scale;
        let h = (v3 - v0).length() * uv_scale;
        let i0 = self.push_vert(v0, n, [0.0, h], c_bot);
        let i1 = self.push_vert(v1, n, [w, h], c_bot);
        let i2 = self.push_vert(v2, n, [w, 0.0], c_top);
        let i3 = self.push_vert(v3, n, [0.0, 0.0], c_top);
        if flip {
            self.indices.extend_from_slice(&[i0, i2, i1, i0, i3, i2]);
        } else {
            self.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
        }
    }

    fn push_quad(&mut self, pts: [Vec3; 4], uv_scale: f32, c_bot: [f32; 4], c_top: [f32; 4]) {
        self.push_quad_oriented(pts, uv_scale, c_bot, c_top, false);
    }

    fn push_tri(&mut self, pts: [Vec3; 3], uvs: [[f32; 2]; 3], c: [f32; 4]) {
        let [v0, v1, v2] = pts;
        let n = (v1 - v0).cross(v2 - v0).normalize_or_zero();
        if n.length_squared() < 1e-6 {
            return;
        }
        let i0 = self.push_vert(v0, n, uvs[0], c);
        let i1 = self.push_vert(v1, n, uvs[1], c);
        let i2 = self.push_vert(v2, n, uvs[2], c);
        self.indices.extend_from_slice(&[i0, i1, i2]);
    }

    /// Adds a rotated box centered horizontally at `center` with y in `[y0, y1]`.
    #[allow(clippy::too_many_arguments)]
    fn push_box(
        &mut self,
        center: [f32; 2],
        y0: f32,
        y1: f32,
        hw: f32,
        hd: f32,
        yaw: f32,
        uv_scale: f32,
        c_bot: [f32; 4],
        c_top: [f32; 4],
    ) {
        let (s, c) = math::sin_cos(yaw);
        let xform = |lx: f32, y: f32, lz: f32| {
            Vec3::new(center[0] + lx * c - lz * s, y, center[1] + lx * s + lz * c)
        };
        let b0 = xform(-hw, y0, hd);
        let b1 = xform(hw, y0, hd);
        let b2 = xform(hw, y0, -hd);
        let b3 = xform(-hw, y0, -hd);
        let t0 = xform(-hw, y1, hd);
        let t1 = xform(hw, y1, hd);
        let t2 = xform(hw, y1, -hd);
        let t3 = xform(-hw, y1, -hd);

        // +Z front, -Z back, +X right, -X left, +Y top
        self.push_quad([b0, b1, t1, t0], uv_scale, c_bot, c_top);
        self.push_quad([b2, b3, t3, t2], uv_scale, c_bot, c_top);
        self.push_quad([b1, b2, t2, t1], uv_scale, c_bot, c_top);
        self.push_quad([b3, b0, t0, t3], uv_scale, c_bot, c_top);
        self.push_quad([t0, t1, t2, t3], uv_scale, c_top, c_top);
    }

    /// Adds a tapered cylinder / turret from `y0` (radius `r0`) to `y1` (radius `r1`).
    #[allow(clippy::too_many_arguments)]
    fn push_cylinder(
        &mut self,
        cx: f32,
        cz: f32,
        y0: f32,
        y1: f32,
        r0: f32,
        r1: f32,
        sides: usize,
        uv_scale: f32,
        cap_top: bool,
        c_bot: [f32; 4],
        c_top: [f32; 4],
    ) {
        let sides = sides.max(5);
        let perim = std::f32::consts::TAU * 0.5 * (r0 + r1);
        let h = (y1 - y0).abs();
        for s in 0..sides {
            let a0 = (s as f32 / sides as f32) * std::f32::consts::TAU;
            let a1 = ((s + 1) as f32 / sides as f32) * std::f32::consts::TAU;
            let (s0, c0) = math::sin_cos(a0);
            let (s1, c1) = math::sin_cos(a1);
            let p00 = Vec3::new(cx + s0 * r0, y0, cz + c0 * r0);
            let p10 = Vec3::new(cx + s1 * r0, y0, cz + c1 * r0);
            let p11 = Vec3::new(cx + s1 * r1, y1, cz + c1 * r1);
            let p01 = Vec3::new(cx + s0 * r1, y1, cz + c0 * r1);
            let n0 = Vec3::new(s0, 0.0, c0);
            let n1 = Vec3::new(s1, 0.0, c1);
            let u0 = (s as f32 / sides as f32) * perim * uv_scale;
            let u1 = ((s + 1) as f32 / sides as f32) * perim * uv_scale;
            let vh = h * uv_scale;

            let i0 = self.push_vert(p00, n0, [u0, vh], c_bot);
            let i1 = self.push_vert(p10, n1, [u1, vh], c_bot);
            let i2 = self.push_vert(p11, n1, [u1, 0.0], c_top);
            let i3 = self.push_vert(p01, n0, [u0, 0.0], c_top);
            self.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);

            if cap_top && r1 > 0.005 {
                let tc = Vec3::new(cx, y1, cz);
                let ic = self.push_vert(tc, Vec3::Y, [0.5, 0.5], c_top);
                let ia = self.push_vert(p01, Vec3::Y, [0.5 + s0 * 0.5, 0.5 + c0 * 0.5], c_top);
                let ib = self.push_vert(p11, Vec3::Y, [0.5 + s1 * 0.5, 0.5 + c1 * 0.5], c_top);
                self.indices.extend_from_slice(&[ic, ia, ib]);
            }
        }
    }

    fn into_mesh_data(self, material: u32) -> Option<MeshData> {
        if self.indices.is_empty() {
            return None;
        }
        Some(MeshData {
            positions: self.positions,
            normals: self.normals,
            uvs: self.uvs,
            colors: self.colors,
            indices: self.indices,
            material,
            bounds: [
                self.min[0],
                self.min[1],
                self.min[2],
                self.max[0],
                self.max[1],
                self.max[2],
            ],
            ..Default::default()
        })
    }
}

struct ArchBuilder {
    meshes: [SubMesh; MAT_COUNT],
}

impl ArchBuilder {
    fn new() -> Self {
        Self {
            meshes: std::array::from_fn(|_| SubMesh::default()),
        }
    }

    fn add_building(&mut self, rb: &ReformedBuilding) {
        let b = &rb.src;
        let floor_y = rb.floor_y;
        let top_y = floor_y + b.height;
        let plinth_top = floor_y + 0.52_f32.min(b.height * 0.35);
        let wall_mat = mat_for_kind(b.material);
        let roof_mat = mat_for_roof(b.roof);

        let ao_bot = [0.76, 0.75, 0.74, 1.0];
        let ao_mid = [0.95, 0.94, 0.92, 1.0];
        let ao_top = [1.0, 0.99, 0.97, 1.0];
        let eave_ao = [0.80, 0.79, 0.77, 1.0];

        if b.round {
            let r = b.half_w;
            // Deep stone plinth tapering gently outward into hillside so round turrets root solidly.
            self.meshes[MAT_STONE].push_cylinder(
                b.x,
                b.z,
                rb.plinth_bottom_y,
                plinth_top,
                r + 0.24,
                r + 0.08,
                16,
                0.55,
                true,
                ao_bot,
                ao_mid,
            );
            // Main cylindrical tower body.
            self.meshes[wall_mat].push_cylinder(
                b.x,
                b.z,
                plinth_top - 0.05,
                top_y,
                r,
                r * 0.98,
                16,
                0.48,
                true,
                ao_mid,
                eave_ao,
            );
            // Wooden cornice ring under eaves.
            self.meshes[MAT_TIMBER].push_cylinder(
                b.x,
                b.z,
                top_y - 0.16,
                top_y + 0.06,
                r + 0.06,
                r + 0.12,
                16,
                0.7,
                true,
                ao_bot,
                ao_mid,
            );
            // Steep storybook witch-hat conical shingled roof with slight flared lower eave!
            let roof_h = (r * 1.48).clamp(1.6, 3.8);
            let mid_y = top_y + roof_h * 0.36;
            self.meshes[roof_mat].push_cylinder(
                b.x,
                b.z,
                top_y - 0.06,
                mid_y,
                r + 0.42,
                r * 0.62,
                16,
                0.62,
                false,
                ao_bot,
                ao_mid,
            );
            self.meshes[roof_mat].push_cylinder(
                b.x,
                b.z,
                mid_y - 0.02,
                top_y + roof_h,
                r * 0.62,
                0.04,
                16,
                0.62,
                true,
                ao_mid,
                ao_top,
            );
            // Finial knob at peak.
            self.meshes[MAT_TIMBER].push_cylinder(
                b.x,
                b.z,
                top_y + roof_h - 0.05,
                top_y + roof_h + 0.35,
                0.08,
                0.03,
                8,
                1.0,
                true,
                ao_mid,
                ao_top,
            );

            // Radial windows & doors on unobstructed sectors of round tower.
            let n_faces = rb.faces.len();
            for face in &rb.faces {
                if face.fully_buried {
                    continue;
                }
                let ang = b.yaw + (face.face_idx as f32 / n_faces as f32) * std::f32::consts::TAU;
                let (sa, ca) = math::sin_cos(ang);
                let fx = b.x + sa * (r + 0.03);
                let fz = b.z + ca * (r + 0.03);
                if face.has_path_door {
                    self.add_arched_door(fx, floor_y, fz, ang, true);
                } else {
                    let start_y = face.obstructed_to_y.max(floor_y + 0.95);
                    let mut wy = start_y;
                    while wy + 0.85 < top_y - 0.25 {
                        self.add_window(fx, wy, fz, ang, false);
                        wy += 1.65;
                    }
                }
            }
            return;
        }

        // Rectangular Cottage / Manor / Keep.
        let hw = b.half_w;
        let hd = b.half_d;

        // 1. Deep ground-hugging stone foundation plinth.
        self.meshes[MAT_STONE].push_box(
            [b.x, b.z],
            rb.plinth_bottom_y,
            plinth_top,
            hw + 0.11,
            hd + 0.11,
            b.yaw,
            0.52,
            ao_bot,
            ao_mid,
        );

        // 2. Main textured wall body.
        self.meshes[wall_mat].push_box(
            [b.x, b.z],
            plinth_top - 0.04,
            top_y,
            hw,
            hd,
            b.yaw,
            0.46,
            ao_mid,
            eave_ao,
        );

        // 3. Storybook half-timber framing (corner posts & cross-beams) on Plaster cottages.
        if b.material == MaterialKind::Plaster {
            let post_r = 0.095;
            for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let (s, c) = math::sin_cos(b.yaw);
                let lx = sx * (hw + 0.02);
                let lz = sz * (hd + 0.02);
                let px = b.x + lx * c - lz * s;
                let pz = b.z + lx * s + lz * c;
                self.meshes[MAT_TIMBER].push_box(
                    [px, pz],
                    plinth_top,
                    top_y + 0.04,
                    post_r,
                    post_r,
                    b.yaw,
                    0.8,
                    ao_bot,
                    ao_mid,
                );
            }
            // Horizontal floor timber stringcourses every 1.9m.
            let mut beam_y = plinth_top + 1.85;
            while beam_y < top_y - 0.3 {
                self.meshes[MAT_TIMBER].push_box(
                    [b.x, b.z],
                    beam_y - 0.07,
                    beam_y + 0.07,
                    hw + 0.04,
                    hd + 0.04,
                    b.yaw,
                    0.75,
                    ao_bot,
                    ao_mid,
                );
                beam_y += 1.9;
            }
        }

        // 4. Contextual Roof Reformation: Lean-To tucked against taller neighbor OR classic Storybook Gable Roof!
        let roof_h = (hw.min(hd) * b.roof_pitch).clamp(1.05, 2.75);
        if let Some(lean_face) = rb.lean_to_face {
            self.add_lean_to_roof(b.x, b.z, top_y, hw, hd, b.yaw, roof_h * 0.82, lean_face, wall_mat, roof_mat);
        } else {
            let ridge_along_x = hw >= hd;
            self.add_gable_roof(b.x, b.z, top_y, hw, hd, b.yaw, roof_h, ridge_along_x, wall_mat, roof_mat);
        }

        // 5. Stone Chimney sprouting from the roofline!
        if rb.has_chimney {
            let (s, c) = math::sin_cos(b.yaw);
            let cx = b.x + (hw * 0.42) * c - (-hd * 0.32) * s;
            let cz = b.z + (hw * 0.42) * s + (-hd * 0.32) * c;
            let ch_top = top_y + roof_h + 0.75;
            self.meshes[MAT_STONE].push_box(
                [cx, cz],
                top_y - 0.2,
                ch_top,
                0.28,
                0.28,
                b.yaw,
                0.75,
                ao_bot,
                ao_top,
            );
            // Chimney cap crown + terracotta flue pot.
            self.meshes[MAT_STONE].push_box(
                [cx, cz],
                ch_top,
                ch_top + 0.12,
                0.34,
                0.34,
                b.yaw,
                0.8,
                ao_mid,
                ao_top,
            );
            self.meshes[MAT_BRICK].push_cylinder(
                cx,
                cz,
                ch_top + 0.1,
                ch_top + 0.36,
                0.13,
                0.11,
                8,
                1.0,
                true,
                ao_mid,
                ao_top,
            );
        }

        // 6. Contextual Doors, Shifted Windows, Flower Boxes, Buttresses & Creeping Ivy per face!
        let (s, c) = math::sin_cos(b.yaw);
        for face in &rb.faces {
            if face.fully_buried {
                continue;
            }
            let (nx, nz, face_dist, face_span, face_yaw) = match face.face_idx {
                0 => (0.0, 1.0, hd, hw * 2.0, b.yaw),
                1 => (0.0, -1.0, hd, hw * 2.0, b.yaw + std::f32::consts::PI),
                2 => (1.0, 0.0, hw, hd * 2.0, b.yaw + std::f32::consts::FRAC_PI_2),
                _ => (-1.0, 0.0, hw, hd * 2.0, b.yaw - std::f32::consts::FRAC_PI_2),
            };
            let rx = nx * c - nz * s;
            let rz = nx * s + nz * c;
            let tx = -rz;
            let tz = rx;
            let center_x = b.x + rx * (face_dist + 0.03);
            let center_z = b.z + rz * (face_dist + 0.03);

            // Arched wooden front door + cobblestone threshold + lantern on path-facing facade.
            let mut window_min_y = face.obstructed_to_y.max(floor_y + 0.92);
            if face.has_path_door {
                self.add_arched_door(center_x, floor_y, center_z, face_yaw, true);
                window_min_y = window_min_y.max(floor_y + 2.15);
            }

            // Story-aware glowing mullioned windows (auto-shifted above any lower neighbor roof!).
            let cols = if face_span >= 4.2 { 2 } else { 1 };
            let mut wy = window_min_y;
            let mut story = 0u32;
            while wy + 0.85 < top_y - 0.22 {
                for col in 0..cols {
                    let lat = if cols == 1 {
                        0.0
                    } else {
                        (col as f32 - 0.5) * (face_span * 0.46)
                    };
                    let wx = center_x + tx * lat;
                    let wz = center_z + tz * lat;
                    self.add_window(wx, wy, wz, face_yaw, story == 0);
                }
                wy += 1.65;
                story += 1;
            }

            // Reinforcing stone buttress where a wall joins this building facade.
            if face.wall_buttress {
                let bx = b.x + rx * (face_dist + 0.24);
                let bz = b.z + rz * (face_dist + 0.24);
                self.meshes[MAT_STONE].push_box(
                    [bx, bz],
                    rb.plinth_bottom_y,
                    (floor_y + 1.5).min(top_y - 0.2),
                    0.32,
                    0.26,
                    face_yaw,
                    0.6,
                    ao_bot,
                    ao_mid,
                );
            }

            // Creeping ivy clusters climbing from the stone foundation on storybook facades!
            if !face.has_path_door
                && face.obstructed_to_y <= floor_y + 0.5
                && (b.id + face.face_idx as u32).is_multiple_of(2)
            {
                let ivy_lat = if face.face_idx % 2 == 0 { -face_span * 0.34 } else { face_span * 0.34 };
                let ix = b.x + rx * (face_dist + 0.06) + tx * ivy_lat;
                let iz = b.z + rz * (face_dist + 0.06) + tz * ivy_lat;
                let ivy_h = (b.height * 0.55).clamp(0.7, 2.2);
                let ivy_col = [0.46, 0.72, 0.36, 1.0];
                let ivy_top = [0.64, 0.88, 0.44, 1.0];
                self.meshes[MAT_IVY].push_box(
                    [ix, iz],
                    floor_y + 0.1,
                    floor_y + ivy_h,
                    0.34,
                    0.07,
                    face_yaw,
                    1.2,
                    ivy_col,
                    ivy_top,
                );
                self.meshes[MAT_IVY].push_box(
                    [ix + tx * 0.22, iz + tz * 0.22],
                    floor_y + 0.15,
                    floor_y + ivy_h * 0.65,
                    0.24,
                    0.08,
                    face_yaw,
                    1.2,
                    ivy_col,
                    ivy_top,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_gable_roof(
        &mut self,
        cx: f32,
        cz: f32,
        base_y: f32,
        hw: f32,
        hd: f32,
        yaw: f32,
        roof_h: f32,
        ridge_along_x: bool,
        wall_mat: usize,
        roof_mat: usize,
    ) {
        let (s, c) = math::sin_cos(yaw);
        let xform = |lx: f32, y: f32, lz: f32| Vec3::new(cx + lx * c - lz * s, y, cz + lx * s + lz * c);
        let ov = 0.34;
        let eave_drop = 0.14;
        let roof_bot = [0.82, 0.80, 0.78, 1.0];
        let roof_top = [1.0, 0.99, 0.97, 1.0];
        let gable_col = [0.94, 0.92, 0.89, 1.0];

        if ridge_along_x {
            let rx = hw + ov;
            let rz = hd + ov;
            let y_eave = base_y - eave_drop;
            let y_peak = base_y + roof_h;
            let thick = 0.12;

            // Two sloped shingle roof planes (+Z slope and -Z slope)
            let p_fl = xform(-rx, y_eave, rz);
            let p_fr = xform(rx, y_eave, rz);
            let p_bl = xform(-rx, y_eave, -rz);
            let p_br = xform(rx, y_eave, -rz);
            let r_l = xform(-rx, y_peak, 0.0);
            let r_r = xform(rx, y_peak, 0.0);

            self.meshes[roof_mat].push_quad_oriented([p_fl, p_fr, r_r, r_l], 0.58, roof_bot, roof_top, true);
            self.meshes[roof_mat].push_quad_oriented([p_br, p_bl, r_l, r_r], 0.58, roof_bot, roof_top, true);

            // Solid roof soffit / bargeboard undersides so roofs look thick & crafted from below.
            let p_fl_u = xform(-rx, y_eave - thick, rz);
            let p_fr_u = xform(rx, y_eave - thick, rz);
            let p_bl_u = xform(-rx, y_eave - thick, -rz);
            let p_br_u = xform(rx, y_eave - thick, -rz);
            let r_l_u = xform(-rx, y_peak - thick, 0.0);
            let r_r_u = xform(rx, y_peak - thick, 0.0);

            self.meshes[MAT_TIMBER].push_quad([p_fr_u, p_fl_u, r_l_u, r_r_u], 0.7, roof_bot, roof_bot);
            self.meshes[MAT_TIMBER].push_quad([p_bl_u, p_br_u, r_r_u, r_l_u], 0.7, roof_bot, roof_bot);
            self.meshes[MAT_TIMBER].push_quad([p_fl_u, p_fr_u, p_fr, p_fl], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([p_br_u, p_bl_u, p_bl, p_br], 0.8, roof_bot, roof_top);
            // Bargeboards at gable ends
            self.meshes[MAT_TIMBER].push_quad([p_fr, p_fr_u, r_r_u, r_r], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([r_r, r_r_u, p_br_u, p_br], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([p_bl, p_bl_u, r_l_u, r_l], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([r_l, r_l_u, p_fl_u, p_fl], 0.8, roof_bot, roof_top);

            // Ridge beam cap
            self.meshes[MAT_TIMBER].push_box([cx, cz], y_peak - 0.05, y_peak + 0.11, rx + 0.04, 0.10, yaw, 0.8, roof_bot, roof_top);

            // Gable end wall triangles (+X and -X)
            let g_fl = xform(-hw, base_y, hd);
            let g_bl = xform(-hw, base_y, -hd);
            let g_tl = xform(-hw, y_peak - 0.04, 0.0);
            let g_fr = xform(hw, base_y, hd);
            let g_br = xform(hw, base_y, -hd);
            let g_tr = xform(hw, y_peak - 0.04, 0.0);
            self.meshes[wall_mat].push_tri([g_fr, g_br, g_tr], [[0.0, 1.0], [1.0, 1.0], [0.5, 0.0]], gable_col);
            self.meshes[wall_mat].push_tri([g_bl, g_fl, g_tl], [[0.0, 1.0], [1.0, 1.0], [0.5, 0.0]], gable_col);
        } else {
            let rx = hw + ov;
            let rz = hd + ov;
            let y_eave = base_y - eave_drop;
            let y_peak = base_y + roof_h;
            let thick = 0.12;

            let p_fl = xform(-rx, y_eave, rz);
            let p_fr = xform(rx, y_eave, rz);
            let p_bl = xform(-rx, y_eave, -rz);
            let p_br = xform(rx, y_eave, -rz);
            let r_f = xform(0.0, y_peak, rz);
            let r_b = xform(0.0, y_peak, -rz);

            self.meshes[roof_mat].push_quad_oriented([p_fr, p_br, r_b, r_f], 0.58, roof_bot, roof_top, true);
            self.meshes[roof_mat].push_quad_oriented([p_bl, p_fl, r_f, r_b], 0.58, roof_bot, roof_top, true);

            let p_fl_u = xform(-rx, y_eave - thick, rz);
            let p_fr_u = xform(rx, y_eave - thick, rz);
            let p_bl_u = xform(-rx, y_eave - thick, -rz);
            let p_br_u = xform(rx, y_eave - thick, -rz);
            let r_f_u = xform(0.0, y_peak - thick, rz);
            let r_b_u = xform(0.0, y_peak - thick, -rz);

            self.meshes[MAT_TIMBER].push_quad([p_br_u, p_fr_u, r_f_u, r_b_u], 0.7, roof_bot, roof_bot);
            self.meshes[MAT_TIMBER].push_quad([p_fl_u, p_bl_u, r_b_u, r_f_u], 0.7, roof_bot, roof_bot);
            self.meshes[MAT_TIMBER].push_quad([p_fr_u, p_br_u, p_br, p_fr], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([p_bl_u, p_fl_u, p_fl, p_bl], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([p_fl, p_fl_u, r_f_u, r_f], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([r_f, r_f_u, p_fr_u, p_fr], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([p_br, p_br_u, r_b_u, r_b], 0.8, roof_bot, roof_top);
            self.meshes[MAT_TIMBER].push_quad([r_b, r_b_u, p_bl_u, p_bl], 0.8, roof_bot, roof_top);

            self.meshes[MAT_TIMBER].push_box([cx, cz], y_peak - 0.05, y_peak + 0.11, 0.10, rz + 0.04, yaw, 0.8, roof_bot, roof_top);

            let g_fl = xform(-hw, base_y, hd);
            let g_fr = xform(hw, base_y, hd);
            let g_tf = xform(0.0, y_peak - 0.04, hd);
            let g_bl = xform(-hw, base_y, -hd);
            let g_br = xform(hw, base_y, -hd);
            let g_tb = xform(0.0, y_peak - 0.04, -hd);
            self.meshes[wall_mat].push_tri([g_fl, g_fr, g_tf], [[0.0, 1.0], [1.0, 1.0], [0.5, 0.0]], gable_col);
            self.meshes[wall_mat].push_tri([g_br, g_bl, g_tb], [[0.0, 1.0], [1.0, 1.0], [0.5, 0.0]], gable_col);
        }
    }

    /// Contextually reformed lean-to roof tucked cleanly against a taller neighboring building!
    #[allow(clippy::too_many_arguments)]
    fn add_lean_to_roof(
        &mut self,
        cx: f32,
        cz: f32,
        base_y: f32,
        hw: f32,
        hd: f32,
        yaw: f32,
        roof_h: f32,
        high_face: usize,
        wall_mat: usize,
        roof_mat: usize,
    ) {
        let (s, c) = math::sin_cos(yaw);
        let xform = |lx: f32, y: f32, lz: f32| Vec3::new(cx + lx * c - lz * s, y, cz + lx * s + lz * c);

        let ov = 0.28;
        let y_low = base_y - 0.12;
        let y_high = base_y + roof_h;
        let thick = 0.12;
        let roof_bot = [0.84, 0.82, 0.80, 1.0];
        let roof_top = [1.0, 0.99, 0.97, 1.0];
        let wall_col = [0.94, 0.92, 0.89, 1.0];

        // Compute the 4 corners explicitly in building local space (0=+Z, 1=-Z, 2=+X, 3=-X high side)
        // so there is zero angle-sign ambiguity.
        // Order: [low_a, low_b, high_b, high_a] for the sloped shingle plane, plus matching wall loft corners.
        let (low_a, low_b, high_b, high_a, w_la, w_lb, w_hb, w_ha) = match high_face {
            0 => (
                // High along +Z, slopes down to -Z
                (-hw - ov, -hd - ov),
                (hw + ov, -hd - ov),
                (hw + ov, hd),
                (-hw - ov, hd),
                (-hw, -hd),
                (hw, -hd),
                (hw, hd),
                (-hw, hd),
            ),
            1 => (
                // High along -Z, slopes down to +Z
                (-hw - ov, hd + ov),
                (hw + ov, hd + ov),
                (hw + ov, -hd),
                (-hw - ov, -hd),
                (-hw, hd),
                (hw, hd),
                (hw, -hd),
                (-hw, -hd),
            ),
            2 => (
                // High along +X, slopes down to -X
                (-hw - ov, -hd - ov),
                (-hw - ov, hd + ov),
                (hw, hd + ov),
                (hw, -hd - ov),
                (-hw, -hd),
                (-hw, hd),
                (hw, hd),
                (hw, -hd),
            ),
            _ => (
                // High along -X, slopes down to +X
                (hw + ov, -hd - ov),
                (hw + ov, hd + ov),
                (-hw, hd + ov),
                (-hw, -hd - ov),
                (hw, -hd),
                (hw, hd),
                (-hw, hd),
                (-hw, -hd),
            ),
        };

        let p0 = xform(low_a.0, y_low, low_a.1);
        let p1 = xform(low_b.0, y_low, low_b.1);
        let p2 = xform(high_b.0, y_high, high_b.1);
        let p3 = xform(high_a.0, y_high, high_a.1);
        self.meshes[roof_mat].push_quad_oriented([p0, p1, p2, p3], 0.60, roof_bot, roof_top, true);

        let u0 = xform(low_a.0, y_low - thick, low_a.1);
        let u1 = xform(low_b.0, y_low - thick, low_b.1);
        let u2 = xform(high_b.0, y_high - thick, high_b.1);
        let u3 = xform(high_a.0, y_high - thick, high_a.1);
        self.meshes[MAT_TIMBER].push_quad([u0, u1, p1, p0], 0.8, roof_bot, roof_top);
        self.meshes[MAT_TIMBER].push_quad([u1, u2, p2, p1], 0.8, roof_bot, roof_top);
        self.meshes[MAT_TIMBER].push_quad([u3, u0, p0, p3], 0.8, roof_bot, roof_top);

        // Two triangular loft end walls closing the sloped lean-to roof cleanly!
        let a0 = xform(w_la.0, base_y, w_la.1);
        let a1 = xform(w_ha.0, base_y, w_ha.1);
        let a2 = xform(w_ha.0, y_high - 0.04, w_ha.1);
        self.meshes[wall_mat].push_tri([a0, a1, a2], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]], wall_col);
        self.meshes[wall_mat].push_tri([a1, a0, a2], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]], wall_col);

        let b0 = xform(w_lb.0, base_y, w_lb.1);
        let b1 = xform(w_hb.0, base_y, w_hb.1);
        let b2 = xform(w_hb.0, y_high - 0.04, w_hb.1);
        self.meshes[wall_mat].push_tri([b0, b1, b2], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]], wall_col);
        self.meshes[wall_mat].push_tri([b1, b0, b2], [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]], wall_col);
    }

    fn add_window(&mut self, wx: f32, wy: f32, wz: f32, yaw: f32, flower_box: bool) {
        let ao_b = [0.85, 0.83, 0.80, 1.0];
        let ao_t = [1.0, 0.99, 0.96, 1.0];
        // Outer oak timber frame
        self.meshes[MAT_TIMBER].push_box([wx, wz], wy, wy + 0.78, 0.31, 0.07, yaw, 1.1, ao_b, ao_t);
        // Warm glowing interior glass pane
        let (s, c) = math::sin_cos(yaw);
        let gx = wx - 0.0 * c + 0.055 * s;
        let gz = wz + 0.0 * s + 0.055 * c;
        let glow_c = [1.0, 0.88, 0.62, 1.0];
        self.meshes[MAT_GLOW].push_box([gx, gz], wy + 0.08, wy + 0.70, 0.23, 0.03, yaw, 1.0, glow_c, glow_c);
        // Mullion crossbars
        let mx = wx + 0.08 * s;
        let mz = wz + 0.08 * c;
        self.meshes[MAT_TIMBER].push_box([mx, mz], wy + 0.07, wy + 0.71, 0.028, 0.025, yaw, 1.0, ao_b, ao_t);
        self.meshes[MAT_TIMBER].push_box([mx, mz], wy + 0.36, wy + 0.42, 0.24, 0.025, yaw, 1.0, ao_b, ao_t);
        // Stone / timber sill
        let sx = wx + 0.09 * s;
        let sz = wz + 0.09 * c;
        self.meshes[MAT_STONE].push_box([sx, sz], wy - 0.08, wy + 0.02, 0.37, 0.11, yaw, 1.0, ao_b, ao_t);

        // Charming wooden flower box with blooming geraniums on ground-story windows!
        if flower_box {
            let fx = wx + 0.14 * s;
            let fz = wz + 0.14 * c;
            self.meshes[MAT_TIMBER].push_box([fx, fz], wy - 0.22, wy - 0.06, 0.33, 0.11, yaw, 1.1, ao_b, ao_t);
            let leaf_c = [0.42, 0.74, 0.32, 1.0];
            let bloom_c = [0.95, 0.38, 0.36, 1.0];
            self.meshes[MAT_IVY].push_box([fx, fz], wy - 0.08, wy + 0.06, 0.30, 0.10, yaw, 1.4, leaf_c, bloom_c);
        }
    }

    fn add_arched_door(&mut self, dx: f32, floor_y: f32, dz: f32, yaw: f32, lantern: bool) {
        let (s, c) = math::sin_cos(yaw);
        let ao_b = [0.78, 0.76, 0.74, 1.0];
        let ao_t = [0.98, 0.96, 0.94, 1.0];
        // Stone surround arch jambs & lintel
        self.meshes[MAT_STONE].push_box([dx, dz], floor_y - 0.1, floor_y + 1.56, 0.56, 0.11, yaw, 0.85, ao_b, ao_t);
        self.meshes[MAT_STONE].push_box([dx, dz], floor_y + 1.48, floor_y + 1.72, 0.44, 0.12, yaw, 0.85, ao_b, ao_t);
        // Heavy oak plank door inset
        let ox = dx + 0.06 * s;
        let oz = dz + 0.06 * c;
        self.meshes[MAT_TIMBER].push_box([ox, oz], floor_y, floor_y + 1.48, 0.41, 0.08, yaw, 0.95, ao_b, ao_t);
        // Cobblestone doorstep threshold
        let tx = dx + 0.34 * s;
        let tz = dz + 0.34 * c;
        self.meshes[MAT_COBBLE].push_box([tx, tz], floor_y - 0.28, floor_y + 0.04, 0.64, 0.34, yaw, 0.8, ao_b, ao_t);

        // Warm glowing iron bracket lantern beside doorway
        if lantern {
            let lx = dx + 0.19 * s + 0.64 * c;
            let lz = dz + 0.19 * c - 0.64 * s;
            self.meshes[MAT_TIMBER].push_box([lx, lz], floor_y + 1.46, floor_y + 1.54, 0.06, 0.14, yaw, 1.0, ao_b, ao_t);
            self.meshes[MAT_GLOW].push_box([lx, lz], floor_y + 1.24, floor_y + 1.46, 0.09, 0.09, yaw, 1.0, [1.0, 0.85, 0.48, 1.0], [1.0, 0.95, 0.72, 1.0]);
        }
    }

    fn add_wall_span(&mut self, span: &WallSpan) {
        let dx = span.b[0] - span.a[0];
        let dz = span.b[1] - span.a[1];
        let len = math::hypot(dx, dz);
        if len < 0.05 {
            return;
        }
        let ux = dx / len;
        let uz = dz / len;
        let nx = -uz;
        let nz = ux;
        let ao_b = [0.76, 0.75, 0.73, 1.0];
        let ao_t = [0.99, 0.98, 0.96, 1.0];

        if span.is_fence {
            // Weathered oak wooden fence: sturdy posts + dual horizontal split rails!
            let post_y0 = span.ya - 0.25;
            let post_y1 = span.ya + span.height;
            let yaw = math::atan2(dx, dz);
            self.meshes[MAT_TIMBER].push_box([span.a[0], span.a[1]], post_y0, post_y1, 0.085, 0.085, yaw, 1.1, ao_b, ao_t);
            for frac in [0.38_f32, 0.76_f32] {
                let ry0a = span.ya + span.height * frac - 0.065;
                let ry1a = span.ya + span.height * frac + 0.065;
                let ry0b = span.yb + span.height * frac - 0.065;
                let ry1b = span.yb + span.height * frac + 0.065;
                self.push_sloped_beam(MAT_TIMBER, span.a, span.b, ry0a, ry1a, ry0b, ry1b, 0.055, 1.0, ao_b, ao_t);
            }
            return;
        }

        // Medieval stone wall draped cleanly over terrain slope with deep ground footing + merlons!
        let mat = mat_for_kind(span.material);
        let half_t = 0.36;
        self.push_sloped_beam(
            mat,
            span.a,
            span.b,
            span.ya - 0.65,
            span.ya + span.height,
            span.yb - 0.65,
            span.yb + span.height,
            half_t,
            0.52,
            ao_b,
            ao_t,
        );
        // Stone coping cap along top of wall.
        self.push_sloped_beam(
            MAT_STONE,
            span.a,
            span.b,
            span.ya + span.height - 0.04,
            span.ya + span.height + 0.10,
            span.yb + span.height - 0.04,
            span.yb + span.height + 0.10,
            half_t + 0.05,
            0.65,
            ao_b,
            ao_t,
        );
        // Individual castle crenellations (merlons) when wall rises above 1.85m!
        if span.height >= 1.85 {
            let yaw = math::atan2(dx, dz);
            let mx = 0.5 * (span.a[0] + span.b[0]);
            let mz = 0.5 * (span.a[1] + span.b[1]);
            let my = 0.5 * (span.ya + span.yb) + span.height + 0.08;
            let merlon_len = (len * 0.42).clamp(0.24, 0.45);
            self.meshes[mat].push_box(
                [mx + nx * (half_t * 0.45), mz + nz * (half_t * 0.45)],
                my,
                my + 0.36,
                0.15,
                merlon_len * 0.5,
                yaw,
                0.7,
                ao_b,
                ao_t,
            );
            self.meshes[mat].push_box(
                [mx - nx * (half_t * 0.45), mz - nz * (half_t * 0.45)],
                my,
                my + 0.36,
                0.15,
                merlon_len * 0.5,
                yaw,
                0.7,
                ao_b,
                ao_t,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_sloped_beam(
        &mut self,
        mat: usize,
        a: [f32; 2],
        b: [f32; 2],
        y0a: f32,
        y1a: f32,
        y0b: f32,
        y1b: f32,
        half_t: f32,
        uv_scale: f32,
        c_bot: [f32; 4],
        c_top: [f32; 4],
    ) {
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let len = math::hypot(dx, dz).max(1e-4);
        let nx = (-dz / len) * half_t;
        let nz = (dx / len) * half_t;

        let al0 = Vec3::new(a[0] + nx, y0a, a[1] + nz);
        let ar0 = Vec3::new(a[0] - nx, y0a, a[1] - nz);
        let bl0 = Vec3::new(b[0] + nx, y0b, b[1] + nz);
        let br0 = Vec3::new(b[0] - nx, y0b, b[1] - nz);

        let al1 = Vec3::new(a[0] + nx, y1a, a[1] + nz);
        let ar1 = Vec3::new(a[0] - nx, y1a, a[1] - nz);
        let bl1 = Vec3::new(b[0] + nx, y1b, b[1] + nz);
        let br1 = Vec3::new(b[0] - nx, y1b, b[1] - nz);

        let m = &mut self.meshes[mat];
        m.push_quad([al0, bl0, bl1, al1], uv_scale, c_bot, c_top);
        m.push_quad([br0, ar0, ar1, br1], uv_scale, c_bot, c_top);
        m.push_quad([al1, bl1, br1, ar1], uv_scale, c_top, c_top);
        m.push_quad([ar0, al0, al1, ar1], uv_scale, c_bot, c_top);
        m.push_quad([bl0, br0, br1, bl1], uv_scale, c_bot, c_top);
    }

    /// Adds a contextually reformed Vaulted Stone Archway (or Wooden Garden Arbor Gate) over a cobblestone path!
    fn add_archway(&mut self, arch: &Archway) {
        // In push_box, yaw rotates local +Z to (-sin(yaw), cos(yaw)), so use box_yaw = -arch.yaw
        // to align local +Z directly along wall direction (sin(arch.yaw), cos(arch.yaw))!
        let (s, c) = math::sin_cos(arch.yaw);
        let box_yaw = -arch.yaw;
        let half_span = arch.span * 0.5;
        let ao_b = [0.76, 0.74, 0.72, 1.0];
        let ao_t = [1.0, 0.98, 0.95, 1.0];
        let lx = arch.x - s * half_span;
        let lz = arch.z - c * half_span;
        let rx = arch.x + s * half_span;
        let rz = arch.z + c * half_span;

        if arch.is_fence_gate {
            // Storybook wooden garden arbor gate with trellis lintel & hanging blooms!
            let h = arch.height.clamp(1.9, 2.5);
            self.meshes[MAT_TIMBER].push_box([lx, lz], arch.y - 0.3, arch.y + h, 0.12, 0.12, box_yaw, 1.0, ao_b, ao_t);
            self.meshes[MAT_TIMBER].push_box([rx, rz], arch.y - 0.3, arch.y + h, 0.12, 0.12, box_yaw, 1.0, ao_b, ao_t);
            self.meshes[MAT_TIMBER].push_box([arch.x, arch.z], arch.y + h - 0.14, arch.y + h + 0.08, 0.16, half_span + 0.32, box_yaw, 0.9, ao_b, ao_t);
            self.meshes[MAT_IVY].push_box(
                [arch.x, arch.z],
                arch.y + h - 0.04,
                arch.y + h + 0.24,
                0.22,
                half_span + 0.15,
                box_yaw,
                1.2,
                [0.24, 0.50, 0.18, 1.0],
                [0.88, 0.44, 0.48, 1.0],
            );
            // Warm hanging lantern at center of arbor.
            self.meshes[MAT_GLOW].push_box(
                [arch.x, arch.z],
                arch.y + h - 0.42,
                arch.y + h - 0.18,
                0.10,
                0.10,
                box_yaw,
                1.0,
                [1.0, 0.85, 0.45, 1.0],
                [1.0, 0.96, 0.76, 1.0],
            );
            return;
        }

        // Vaulted Medieval Stone Archway / Gatehouse!
        let mat = mat_for_kind(arch.material);
        let pier_h = (arch.height * 0.62).max(1.55);
        let top_h = arch.height + 0.55;
        let thick = 0.44;

        // Left & right flanking stone gate piers aligned cleanly along wall direction
        self.meshes[mat].push_box([lx, lz], arch.y - 0.5, arch.y + top_h, thick, 0.38, box_yaw, 0.55, ao_b, ao_t);
        self.meshes[mat].push_box([rx, rz], arch.y - 0.5, arch.y + top_h, thick, 0.38, box_yaw, 0.55, ao_b, ao_t);

        // Curved arch voussoirs spanning between left & right piers
        let arch_segs = 7usize;
        let arch_r = (half_span - 0.18).max(0.45);
        let spring_y = arch.y + pier_h;
        for k in 0..arch_segs {
            let t0 = k as f32 / arch_segs as f32;
            let t1 = (k + 1) as f32 / arch_segs as f32;
            let tm = 0.5 * (t0 + t1);
            let ang = tm * std::f32::consts::PI;
            let along = -math::cos(ang) * arch_r;
            let ay = spring_y + math::sin(ang) * (arch_r * 0.72);
            let vx = arch.x + s * along;
            let vz = arch.z + c * along;
            let block_top = (arch.y + top_h).max(ay + 0.36);
            self.meshes[mat].push_box(
                [vx, vz],
                ay,
                block_top,
                thick * 0.94,
                (arch_r * 0.34).max(0.22),
                box_yaw,
                0.58,
                ao_b,
                ao_t,
            );
        }

        // Stone parapet cap + decorative merlons across the top of the gatehouse!
        self.meshes[MAT_STONE].push_box(
            [arch.x, arch.z],
            arch.y + top_h - 0.04,
            arch.y + top_h + 0.14,
            thick + 0.08,
            half_span + 0.42,
            box_yaw,
            0.65,
            ao_b,
            ao_t,
        );
        for side in [-1.0_f32, 0.0, 1.0] {
            let mx = arch.x + s * (side * (half_span * 0.72));
            let mz = arch.z + c * (side * (half_span * 0.72));
            self.meshes[MAT_STONE].push_box(
                [mx, mz],
                arch.y + top_h + 0.12,
                arch.y + top_h + 0.46,
                thick * 0.85,
                0.24,
                box_yaw,
                0.7,
                ao_b,
                ao_t,
            );
        }

        // Suspended warm iron gatehouse lantern beneath the keystone!
        let keystone_y = spring_y + arch_r * 0.72;
        self.meshes[MAT_TIMBER].push_box([arch.x, arch.z], keystone_y - 0.25, keystone_y + 0.05, 0.03, 0.03, box_yaw, 1.0, ao_b, ao_t);
        self.meshes[MAT_GLOW].push_box(
            [arch.x, arch.z],
            keystone_y - 0.50,
            keystone_y - 0.24,
            0.12,
            0.12,
            box_yaw,
            1.0,
            [1.0, 0.84, 0.42, 1.0],
            [1.0, 0.96, 0.72, 1.0],
        );
    }

    /// Corner bastion pillar / round wall turret or oak fence corner post with lantern!
    fn add_bastion_post(&mut self, post: &BastionPost) {
        let ao_b = [0.76, 0.74, 0.72, 1.0];
        let ao_t = [1.0, 0.98, 0.96, 1.0];
        if post.is_fence {
            self.meshes[MAT_TIMBER].push_box(
                [post.x, post.z],
                post.y - 0.35,
                post.y + post.height,
                post.radius,
                post.radius,
                0.0,
                1.0,
                ao_b,
                ao_t,
            );
            self.meshes[MAT_TIMBER].push_box(
                [post.x, post.z],
                post.y + post.height,
                post.y + post.height + 0.09,
                post.radius + 0.04,
                post.radius + 0.04,
                0.0,
                1.0,
                ao_b,
                ao_t,
            );
            if post.lantern {
                self.meshes[MAT_GLOW].push_box(
                    [post.x, post.z],
                    post.y + post.height + 0.09,
                    post.y + post.height + 0.27,
                    0.08,
                    0.08,
                    0.0,
                    1.0,
                    [1.0, 0.85, 0.45, 1.0],
                    [1.0, 0.96, 0.75, 1.0],
                );
            }
            return;
        }

        let mat = mat_for_kind(post.material);
        self.meshes[mat].push_cylinder(
            post.x,
            post.z,
            post.y - 0.65,
            post.y + post.height,
            post.radius + 0.06,
            post.radius,
            12,
            0.6,
            true,
            ao_b,
            ao_t,
        );
        // Corbelled stone cap crown
        self.meshes[MAT_STONE].push_cylinder(
            post.x,
            post.z,
            post.y + post.height - 0.04,
            post.y + post.height + 0.14,
            post.radius + 0.04,
            post.radius + 0.09,
            12,
            0.7,
            true,
            ao_b,
            ao_t,
        );
        if post.lantern {
            self.meshes[MAT_GLOW].push_cylinder(
                post.x,
                post.z,
                post.y + post.height + 0.14,
                post.y + post.height + 0.34,
                0.10,
                0.10,
                8,
                1.0,
                true,
                [1.0, 0.84, 0.44, 1.0],
                [1.0, 0.96, 0.76, 1.0],
            );
            self.meshes[MAT_TIMBER].push_cylinder(
                post.x,
                post.z,
                post.y + post.height + 0.33,
                post.y + post.height + 0.45,
                0.14,
                0.02,
                8,
                1.0,
                true,
                ao_b,
                ao_t,
            );
        }
    }

    fn finish(self, window_glow: f32) -> Option<Model> {
        let textures = vec![
            "stone_albedo.tex".to_string(),
            "stone_normal.tex".to_string(),
            "stone_mr.tex".to_string(),
            "plaster_albedo.tex".to_string(),
            "plaster_normal.tex".to_string(),
            "plaster_mr.tex".to_string(),
            "brick_albedo.tex".to_string(),
            "brick_normal.tex".to_string(),
            "brick_mr.tex".to_string(),
            "moss_stone_albedo.tex".to_string(),
            "moss_stone_normal.tex".to_string(),
            "moss_stone_mr.tex".to_string(),
            "timber_albedo.tex".to_string(),
            "timber_normal.tex".to_string(),
            "timber_mr.tex".to_string(),
            "shingle_albedo.tex".to_string(),
            "shingle_normal.tex".to_string(),
            "shingle_mr.tex".to_string(),
            "cobble_albedo.tex".to_string(),
            "cobble_normal.tex".to_string(),
            "cobble_mr.tex".to_string(),
            "foliage_albedo.tex".to_string(),
            "foliage_normal.tex".to_string(),
        ];

        let pbr = |name: &str, alb: u32, norm: u32, mr: u32, tint: [f32; 3], rim: f32, ds: bool| MaterialData {
            name: name.into(),
            base_color: [tint[0], tint[1], tint[2], 1.0],
            metallic: 0.0,
            roughness: 1.0,
            rim,
            base_color_texture: Some(alb),
            normal_texture: Some(norm),
            metallic_roughness_texture: Some(mr),
            normal_scale: 1.0,
            double_sided: ds,
            ..Default::default()
        };

        let materials = vec![
            pbr("stone", 0, 1, 2, [1.0, 1.0, 1.0], 0.20, false),
            pbr("plaster", 3, 4, 5, [1.0, 1.0, 1.0], 0.16, false),
            pbr("brick", 6, 7, 8, [1.0, 1.0, 1.0], 0.20, false),
            pbr("moss_stone", 9, 10, 11, [1.0, 1.0, 1.0], 0.22, false),
            pbr("timber", 12, 13, 14, [1.0, 1.0, 1.0], 0.14, true),
            pbr("roof_terracotta", 15, 16, 17, RoofTint::Terracotta.linear_rgb(), 0.24, true),
            pbr("roof_slate", 15, 16, 17, RoofTint::Slate.linear_rgb(), 0.24, true),
            pbr("roof_sage", 15, 16, 17, RoofTint::Sage.linear_rgb(), 0.22, true),
            pbr("roof_honey", 15, 16, 17, RoofTint::Honey.linear_rgb(), 0.24, true),
            pbr("cobble", 18, 19, 20, [1.0, 1.0, 1.0], 0.16, false),
            MaterialData {
                name: "window_glow".into(),
                base_color: [0.96, 0.78, 0.42, 1.0],
                metallic: 0.0,
                roughness: 0.25,
                emissive: [1.0 * window_glow, 0.72 * window_glow, 0.30 * window_glow],
                ..Default::default()
            },
            MaterialData {
                name: "ivy".into(),
                base_color: [1.0, 1.0, 1.0, 1.0],
                metallic: 0.0,
                roughness: 0.82,
                rim: 0.25,
                sheen_color: [0.35, 0.55, 0.22],
                sheen_roughness: 0.7,
                base_color_texture: Some(21),
                normal_texture: Some(22),
                normal_scale: 0.85,
                ..Default::default()
            },
        ];

        let mut meshes = Vec::new();
        let mut nodes = Vec::new();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];

        for (mat_idx, sub) in self.meshes.into_iter().enumerate() {
            if let Some(m) = sub.into_mesh_data(mat_idx as u32) {
                for a in 0..3 {
                    min[a] = min[a].min(m.bounds[a]);
                    max[a] = max[a].max(m.bounds[a + 3]);
                }
                let mesh_i = meshes.len() as u32;
                meshes.push(m);
                nodes.push(Node {
                    mesh: Some(mesh_i),
                    ..Default::default()
                });
            }
        }

        if meshes.is_empty() {
            return None;
        }

        Some(Model {
            bounds: [min[0], min[1], min[2], max[0], max[1], max[2]],
            meshes,
            materials,
            textures,
            nodes,
            ..Default::default()
        })
    }
}

pub fn build_structures_model(state: &GladeState, reformed: &ReformedGlade) -> Option<Model> {
    let mut builder = ArchBuilder::new();
    for rb in &reformed.buildings {
        builder.add_building(rb);
    }
    for span in &reformed.wall_spans {
        builder.add_wall_span(span);
    }
    for arch in &reformed.arches {
        builder.add_archway(arch);
    }
    for post in &reformed.posts {
        builder.add_bastion_post(post);
    }
    builder.finish(state.time_of_day.window_glow())
}
