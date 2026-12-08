//! Procedural PBR storybook foliage builder: gnarled branching oaks, golden birches,
//! tall cypresses, flowering garden shrubs, pond reeds, and floating water-lily pads.

use exact_game::asset::{MaterialData, MeshData, Model, Node};
use exact_game::{math, Vec3};

use crate::reformation::inside_any_building;
use crate::terrain::dist_to_segment;
use crate::types::{GladeState, Tree, TreeKind, GRID_N, WATER_LEVEL, WORLD_HALF, WORLD_SIZE};

const FMAT_BARK: usize = 0;
const FMAT_CANOPY: usize = 1;
const FMAT_BLOSSOM: usize = 2;
const FMAT_COUNT: usize = 3;

#[derive(Default)]
struct FolSub {
    positions: Vec<f32>,
    normals: Vec<f32>,
    uvs: Vec<f32>,
    colors: Vec<f32>,
    indices: Vec<u32>,
    min: [f32; 3],
    max: [f32; 3],
    has: bool,
}

impl FolSub {
    fn vert(&mut self, p: Vec3, n: Vec3, uv: [f32; 2], c: [f32; 4]) -> u32 {
        let i = (self.positions.len() / 3) as u32;
        self.positions.extend_from_slice(&[p.x, p.y, p.z]);
        self.normals.extend_from_slice(&[n.x, n.y, n.z]);
        self.uvs.extend_from_slice(&uv);
        self.colors.extend_from_slice(&c);
        if !self.has {
            self.min = [p.x, p.y, p.z];
            self.max = [p.x, p.y, p.z];
            self.has = true;
        } else {
            self.min[0] = self.min[0].min(p.x);
            self.min[1] = self.min[1].min(p.y);
            self.min[2] = self.min[2].min(p.z);
            self.max[0] = self.max[0].max(p.x);
            self.max[1] = self.max[1].max(p.y);
            self.max[2] = self.max[2].max(p.z);
        }
        i
    }

    /// Tapered organic wood branch / trunk tube from `p0` (radius `r0`) to `p1` (radius `r1`).
    fn push_branch(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        radii: [f32; 2],
        sides: usize,
        colors: [[f32; 4]; 2],
    ) {
        let [r0, r1] = radii;
        let [c_bot, c_top] = colors;
        let axis = p1 - p0;
        let len = axis.length();
        if len < 1e-4 {
            return;
        }
        let up = axis / len;
        let ref_v = if up.y.abs() < 0.92 { Vec3::Y } else { Vec3::X };
        let right = up.cross(ref_v).normalize();
        let fwd = right.cross(up).normalize();
        let sides = sides.max(5);

        for s in 0..sides {
            let a0 = (s as f32 / sides as f32) * std::f32::consts::TAU;
            let a1 = ((s + 1) as f32 / sides as f32) * std::f32::consts::TAU;
            let (s0, c0) = math::sin_cos(a0);
            let (s1, c1) = math::sin_cos(a1);
            let d0 = right * c0 + fwd * s0;
            let d1 = right * c1 + fwd * s1;
            let v00 = p0 + d0 * r0;
            let v10 = p0 + d1 * r0;
            let v11 = p1 + d1 * r1;
            let v01 = p1 + d0 * r1;

            let u0 = s as f32 / sides as f32 * 2.0;
            let u1 = (s + 1) as f32 / sides as f32 * 2.0;
            let vh = len * 0.75;
            let i0 = self.vert(v00, d0, [u0, vh], c_bot);
            let i1 = self.vert(v10, d1, [u1, vh], c_bot);
            let i2 = self.vert(v11, d1, [u1, 0.0], c_top);
            let i3 = self.vert(v01, d0, [u0, 0.0], c_top);
            self.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
        }
    }

    /// Billowing stylized storybook leaf-puff lobe with outward-blended canopy normals
    /// (Ghibli / Tiny Glade soft sunlit cloud-canopy shading, zero harsh sphere seams!).
    #[allow(clippy::too_many_arguments)]
    fn push_leaf_puff(
        &mut self,
        center: Vec3,
        canopy_center: Vec3,
        rx: f32,
        ry: f32,
        rz: f32,
        seed: f32,
        c_shade: [f32; 3],
        c_sun: [f32; 3],
    ) {
        let rings = 9usize;
        let segs = 14usize;
        let base_idx = (self.positions.len() / 3) as u32;

        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * std::f32::consts::PI;
            let (sp, cp) = math::sin_cos(phi);
            for s in 0..=segs {
                let u = s as f32 / segs as f32;
                let theta = u * std::f32::consts::TAU;
                let (st, ct) = math::sin_cos(theta);
                let dir = Vec3::new(sp * ct, cp, sp * st);

                // Soft bumpy organic leaf-cluster silhouette perturbation.
                let bump = 1.0
                    + 0.10 * math::sin(theta * 3.0 + phi * 2.0 + seed)
                    + 0.06 * math::cos(theta * 5.0 - phi * 3.0 + seed * 1.7);
                let pos = center + Vec3::new(dir.x * rx * bump, dir.y * ry * bump, dir.z * rz * bump);

                // Blend local puff normal with macro canopy outward normal for soft painterly volume!
                let macro_n = (pos - canopy_center).normalize_or_zero();
                let n = (dir * 0.28 + macro_n * 0.72).normalize_or_zero();

                // Vertical sunlit crown gradient + rich deep bottom canopy ambient occlusion.
                let sun_t = ((n.y * 0.65 + 0.52) + 0.12 * bump - 0.12).clamp(0.0, 1.0);
                let col = [
                    math::lerp(c_shade[0], c_sun[0], sun_t),
                    math::lerp(c_shade[1], c_sun[1], sun_t),
                    math::lerp(c_shade[2], c_sun[2], sun_t),
                    1.0,
                ];
                self.vert(pos, n, [u * 1.6, v * 1.4], col);
            }
        }

        let stride = (segs + 1) as u32;
        for r in 0..rings {
            for s in 0..segs {
                let i00 = base_idx + r as u32 * stride + s as u32;
                let i10 = i00 + 1;
                let i01 = i00 + stride;
                let i11 = i01 + 1;
                self.indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
            }
        }
    }

    /// Floating emerald water-lily pad disk with tiny wedge notch.
    fn push_lily_pad(&mut self, cx: f32, y: f32, cz: f32, radius: f32, angle: f32, col: [f32; 4]) {
        let segs = 7usize;
        let center_i = self.vert(Vec3::new(cx, y, cz), Vec3::Y, [0.5, 0.5], col);
        let mut rim = Vec::with_capacity(segs + 1);
        for s in 0..=segs {
            let a = angle + (s as f32 / segs as f32) * (std::f32::consts::TAU * 0.88);
            let (sa, ca) = math::sin_cos(a);
            let p = Vec3::new(cx + sa * radius, y, cz + ca * radius);
            rim.push(self.vert(p, Vec3::Y, [0.5 + sa * 0.45, 0.5 + ca * 0.45], col));
        }
        for s in 0..segs {
            self.indices.extend_from_slice(&[center_i, rim[s], rim[s + 1]]);
        }
    }

    fn into_mesh(self, material: u32) -> Option<MeshData> {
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

fn hash_f(seed: u32) -> f32 {
    let mut x = seed;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00ff_ffff) as f32 / 16_777_216.0
}

fn add_tree(subs: &mut [FolSub; FMAT_COUNT], tree: &Tree, ground_y: f32) {
    let s = tree.scale.clamp(0.45, 2.2);
    let sd = tree.seed;
    let base = Vec3::new(tree.x, ground_y - 0.14, tree.z);
    let rot = hash_f(sd.wrapping_mul(73) + 11) * std::f32::consts::TAU;
    let (sr, cr) = math::sin_cos(rot);
    let lean_x = (hash_f(sd + 31) - 0.5) * 0.35 * s;
    let lean_z = (hash_f(sd + 59) - 0.5) * 0.35 * s;

    match tree.kind {
        TreeKind::Oak => {
            let trunk_h = 2.65 * s;
            let bark_b = [0.76, 0.72, 0.68, 1.0];
            let bark_t = [0.95, 0.90, 0.84, 1.0];
            let mid = base + Vec3::new(lean_x * 0.45, trunk_h * 0.55, lean_z * 0.45);
            let crown_base = base + Vec3::new(lean_x, trunk_h, lean_z);
            subs[FMAT_BARK].push_branch(base, mid, [0.34 * s, 0.24 * s], 7, [bark_b, bark_t]);
            subs[FMAT_BARK].push_branch(mid, crown_base, [0.24 * s, 0.15 * s], 6, [bark_b, bark_t]);

            // Spreading crooked oak boughs tucked cleanly inside billowing rich emerald leaf puffs
            let canopy_center = crown_base + Vec3::new(0.0, 1.25 * s, 0.0);
            let shade = [0.06, 0.22, 0.07];
            let sun = [0.34, 0.58, 0.14];

            for b in 0..4 {
                let ang = rot + b as f32 * (std::f32::consts::TAU / 4.0) + hash_f(sd + b * 17) * 0.5;
                let (sa, ca) = math::sin_cos(ang);
                let reach = (1.02 + hash_f(sd + b * 29) * 0.42) * s;
                let b_tip = crown_base + Vec3::new(sa * reach, (0.55 + hash_f(sd + b * 41) * 0.48) * s, ca * reach);
                let b_end = crown_base + (b_tip - crown_base) * 0.72;
                subs[FMAT_BARK].push_branch(
                    crown_base - Vec3::Y * 0.25 * s,
                    b_end,
                    [0.13 * s, 0.06 * s],
                    5,
                    [bark_b, bark_t],
                );
                let puff_r = (1.18 + hash_f(sd + b * 67) * 0.36) * s;
                subs[FMAT_CANOPY].push_leaf_puff(
                    b_tip + Vec3::Y * 0.28 * s,
                    canopy_center,
                    puff_r,
                    puff_r * 0.80,
                    puff_r,
                    (sd + b * 13) as f32 * 0.7,
                    shade,
                    sun,
                );
            }
            // Central upper billowing crown dome
            subs[FMAT_CANOPY].push_leaf_puff(
                canopy_center + Vec3::Y * 0.55 * s,
                canopy_center,
                1.52 * s,
                1.18 * s,
                1.48 * s,
                sd as f32 * 1.13,
                shade,
                sun,
            );
        }
        TreeKind::Birch => {
            // Graceful white-silver storybook birch with warm sunlit golden-amber foliage!
            let trunk_h = 3.1 * s;
            let bark_b = [1.18, 1.16, 1.12, 1.0];
            let bark_t = [1.45, 1.42, 1.38, 1.0];
            let mid = base + Vec3::new(lean_x * 0.5, trunk_h * 0.55, lean_z * 0.5);
            let top = base + Vec3::new(lean_x * 1.1, trunk_h, lean_z * 1.1);
            subs[FMAT_BARK].push_branch(base, mid, [0.20 * s, 0.14 * s], 6, [bark_b, bark_t]);
            subs[FMAT_BARK].push_branch(mid, top, [0.14 * s, 0.08 * s], 6, [bark_b, bark_t]);

            let canopy_center = top + Vec3::Y * 0.9 * s;
            let shade = [0.46, 0.30, 0.06];
            let sun = [0.88, 0.68, 0.16];
            for k in 0..4 {
                let ang = rot + k as f32 * 1.57;
                let (sa, ca) = math::sin_cos(ang);
                let off = Vec3::new(sa * 0.75 * s, (0.2 + k as f32 * 0.32) * s, ca * 0.75 * s);
                subs[FMAT_CANOPY].push_leaf_puff(
                    top + off,
                    canopy_center,
                    0.95 * s,
                    0.82 * s,
                    0.95 * s,
                    (sd + k * 23) as f32,
                    shade,
                    sun,
                );
            }
            subs[FMAT_CANOPY].push_leaf_puff(
                canopy_center + Vec3::Y * 0.75 * s,
                canopy_center,
                1.08 * s,
                1.05 * s,
                1.08 * s,
                sd as f32,
                shade,
                sun,
            );
        }
        TreeKind::Cypress => {
            // Tall slender storybook Mediterranean cypress spire!
            let trunk_h = 1.45 * s;
            let top = base + Vec3::new(lean_x * 0.25, trunk_h, lean_z * 0.25);
            subs[FMAT_BARK].push_branch(base, top, [0.22 * s, 0.14 * s], 6, [[0.7, 0.65, 0.6, 1.0], [0.85, 0.8, 0.75, 1.0]]);
            let canopy_center = base + Vec3::Y * 3.2 * s;
            let shade = [0.05, 0.19, 0.11];
            let sun = [0.20, 0.42, 0.20];
            let tiers: [(f32, f32, f32); 5] = [
                (1.5, 0.92, 0.95),
                (2.4, 0.82, 0.95),
                (3.3, 0.66, 0.92),
                (4.1, 0.48, 0.85),
                (4.8, 0.28, 0.72),
            ];
            for (idx, (ty, rad, ry)) in tiers.into_iter().enumerate() {
                subs[FMAT_CANOPY].push_leaf_puff(
                    base + Vec3::new(sr * 0.06 * idx as f32, ty * s, cr * 0.06 * idx as f32),
                    canopy_center,
                    rad * s,
                    ry * s,
                    rad * s,
                    (sd + idx as u32 * 19) as f32,
                    shade,
                    sun,
                );
            }
        }
        TreeKind::Bush => {
            // Plump lush flowering garden shrub with dense overlapping emerald puffs & bright blossoms!
            let canopy_center = base + Vec3::Y * 0.55 * s;
            let shade = [0.07, 0.25, 0.08];
            let sun = [0.30, 0.58, 0.15];
            // Central full dome
            subs[FMAT_CANOPY].push_leaf_puff(
                base + Vec3::Y * 0.62 * s,
                canopy_center,
                0.78 * s,
                0.62 * s,
                0.78 * s,
                sd as f32,
                shade,
                sun,
            );
            for k in 0..4 {
                let ang = rot + k as f32 * 1.57;
                let (sa, ca) = math::sin_cos(ang);
                let off = Vec3::new(sa * 0.44 * s, (0.48 + 0.10 * (k % 2) as f32) * s, ca * 0.44 * s);
                subs[FMAT_CANOPY].push_leaf_puff(
                    base + off,
                    canopy_center,
                    0.56 * s,
                    0.46 * s,
                    0.56 * s,
                    (sd + k * 17) as f32,
                    shade,
                    sun,
                );
            }
            // Delicate flowering blossom clusters peeking from the sunlit bush top!
            let bloom_pick = sd % 3;
            let (b_sh, b_su) = match bloom_pick {
                0 => ([0.84, 0.28, 0.36], [1.0, 0.64, 0.68]), // wild rose
                1 => ([0.90, 0.68, 0.18], [1.0, 0.94, 0.52]), // honeysuckle gold
                _ => ([0.60, 0.42, 0.84], [0.90, 0.78, 1.0]), // lilac lavender
            };
            for k in 0..4 {
                let ang = rot + 0.5 + k as f32 * 1.57;
                let (sa, ca) = math::sin_cos(ang);
                let p = base + Vec3::new(sa * 0.46 * s, (0.82 + 0.12 * (k % 2) as f32) * s, ca * 0.46 * s);
                subs[FMAT_BLOSSOM].push_leaf_puff(p, canopy_center, 0.19 * s, 0.16 * s, 0.19 * s, k as f32, b_sh, b_su);
            }
        }
    }
}

/// Automatically scatters floating emerald lily pads, lotus blooms, and shoreline cattail reeds
/// in any pond basin carved below `WATER_LEVEL`!
fn add_pond_flora(subs: &mut [FolSub; FMAT_COUNT], state: &GladeState) {
    let terrain = &state.terrain;
    let step = 3usize;
    for gz in (4..GRID_N - 4).step_by(step) {
        for gx in (4..GRID_N - 4).step_by(step) {
            let u = gx as f32 / (GRID_N as f32 - 1.0);
            let v = gz as f32 / (GRID_N as f32 - 1.0);
            let wx = -WORLD_HALF + u * WORLD_SIZE;
            let wz = -WORLD_HALF + v * WORLD_SIZE;
            let seed = (gx as u32).wrapping_mul(73856093) ^ (gz as u32).wrapping_mul(19349663);
            let jx = (hash_f(seed) - 0.5) * 1.1;
            let jz = (hash_f(seed + 13) - 0.5) * 1.1;
            let x = wx + jx;
            let z = wz + jz;

            if inside_any_building(&state.buildings, x, z) {
                continue;
            }
            let h = terrain.height_at(x, z);
            let depth = WATER_LEVEL - h;

            if depth > 0.14 && depth < 1.3 && hash_f(seed + 29) > 0.48 {
                let pad_r = 0.22 + hash_f(seed + 41) * 0.20;
                let ang = hash_f(seed + 53) * std::f32::consts::TAU;
                subs[FMAT_CANOPY].push_lily_pad(
                    x,
                    WATER_LEVEL + 0.025,
                    z,
                    pad_r,
                    ang,
                    [0.24, 0.56, 0.20, 1.0],
                );
                // Delicate pink water-lily lotus flower on ~35% of pads!
                if hash_f(seed + 71) > 0.65 {
                    subs[FMAT_BLOSSOM].push_leaf_puff(
                        Vec3::new(x, WATER_LEVEL + 0.09, z),
                        Vec3::new(x, WATER_LEVEL, z),
                        0.11,
                        0.08,
                        0.11,
                        seed as f32,
                        [0.85, 0.42, 0.52],
                        [1.0, 0.86, 0.90],
                    );
                }
            } else if (-0.18..=0.14).contains(&depth) && terrain.path_at(x, z) < 0.2 && hash_f(seed + 83) > 0.52 {
                // Graceful shoreline cattail reed cluster along pond banks!
                for r in 0..3 {
                    let rx = x + (hash_f(seed + r * 17) - 0.5) * 0.35;
                    let rz = z + (hash_f(seed + r * 31) - 0.5) * 0.35;
                    let rh = 0.72 + hash_f(seed + r * 43) * 0.48;
                    let p0 = Vec3::new(rx, h - 0.05, rz);
                    let p1 = Vec3::new(rx + (hash_f(seed + r * 59) - 0.5) * 0.18, h + rh, rz + (hash_f(seed + r * 67) - 0.5) * 0.18);
                    subs[FMAT_CANOPY].push_branch(p0, p1, [0.032, 0.012], 5, [[0.18, 0.38, 0.14, 1.0], [0.38, 0.62, 0.22, 1.0]]);
                    if r == 0 {
                        let head0 = p1 - (p1 - p0).normalize() * 0.24;
                        let head1 = p1 - (p1 - p0).normalize() * 0.05;
                        subs[FMAT_BARK].push_branch(head0, head1, [0.045, 0.042], 6, [[0.42, 0.26, 0.16, 1.0], [0.50, 0.32, 0.20, 1.0]]);
                    }
                }
            }
        }
    }
}

pub fn build_foliage_model(state: &GladeState) -> Option<Model> {
    let mut subs: [FolSub; FMAT_COUNT] = std::array::from_fn(|_| FolSub::default());

    for tree in &state.trees {
        let ground_y = state.terrain.height_at(tree.x, tree.z);
        // Gracefully skip trees submerged deep in a newly carved pond.
        if ground_y < WATER_LEVEL - 0.12 {
            continue;
        }
        add_tree(&mut subs, tree, ground_y);
    }

    add_pond_flora(&mut subs, state);

    let textures = vec![
        "bark_albedo.tex".to_string(),
        "bark_normal.tex".to_string(),
        "bark_mr.tex".to_string(),
        "foliage_albedo.tex".to_string(),
        "foliage_normal.tex".to_string(),
    ];

    let materials = vec![
        MaterialData {
            name: "tree_bark".into(),
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            rim: 0.16,
            base_color_texture: Some(0),
            normal_texture: Some(1),
            metallic_roughness_texture: Some(2),
            normal_scale: 1.0,
            ..Default::default()
        },
        MaterialData {
            name: "tree_canopy".into(),
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.86,
            rim: 0.22,
            sheen_color: [0.30, 0.50, 0.14],
            sheen_roughness: 0.72,
            base_color_texture: Some(3),
            normal_texture: Some(4),
            normal_scale: 0.42,
            ..Default::default()
        },
        MaterialData {
            name: "blossoms".into(),
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.72,
            rim: 0.30,
            sheen_color: [0.8, 0.65, 0.7],
            sheen_roughness: 0.6,
            base_color_texture: Some(3),
            normal_texture: Some(4),
            normal_scale: 0.55,
            ..Default::default()
        },
    ];

    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];

    for (mat_idx, sub) in subs.into_iter().enumerate() {
        if let Some(m) = sub.into_mesh(mat_idx as u32) {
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

/// Populates the starter glade with a lush framing grove of oaks, golden birches, cypresses,
/// and flowering bushes hugging the hillsides, pond bank, and archway approaches.
pub fn populate_starter_foliage(g: &mut GladeState) {
    let placements: [(f32, f32, f32, TreeKind); 30] = [
        // Framing Oaks, Golden Birches & Cypresses on the hills behind & flanking the cottage
        (-10.2, -6.8, 1.25, TreeKind::Oak),
        (-6.8, -9.6, 1.18, TreeKind::Birch),
        (-2.2, -9.2, 1.30, TreeKind::Oak),
        (2.8, -9.8, 1.15, TreeKind::Cypress),
        (5.6, -8.4, 1.24, TreeKind::Oak),
        (8.8, -6.5, 1.20, TreeKind::Birch),
        (11.6, -2.4, 1.28, TreeKind::Oak),
        (12.8, 2.2, 1.16, TreeKind::Cypress),
        // Scenic overhanging birch & oak framing the far east side of the pond (keeps front pond vista completely open!)
        (16.2, 1.8, 1.24, TreeKind::Oak),
        (16.8, 7.6, 1.16, TreeKind::Birch),
        (18.0, 12.2, 1.22, TreeKind::Oak),
        (-9.6, 10.4, 1.15, TreeKind::Birch),
        (-12.6, 5.2, 1.28, TreeKind::Oak),
        (-12.0, -1.4, 1.18, TreeKind::Cypress),
        (-13.2, -6.2, 1.25, TreeKind::Oak),
        (-16.2, -10.8, 1.42, TreeKind::Oak),
        // Distant outer meadow grove silhouettes for rich horizon depth
        (-11.8, -14.2, 1.38, TreeKind::Birch),
        (-5.4, -15.6, 1.38, TreeKind::Cypress),
        (6.8, -15.0, 1.40, TreeKind::Oak),
        (15.2, -9.5, 1.36, TreeKind::Birch),
        (16.6, 7.6, 1.38, TreeKind::Oak),
        (-15.8, 11.2, 1.34, TreeKind::Oak),
        // Flowering garden bushes nestled organically around the cottage, archway, fence & pond!
        (-5.8, 2.6, 0.88, TreeKind::Bush),
        (-1.2, 5.9, 0.84, TreeKind::Bush),
        (2.5, -3.1, 0.92, TreeKind::Bush),
        (-7.4, -4.6, 0.96, TreeKind::Bush),
        (4.1, 0.9, 0.80, TreeKind::Bush),
        (8.2, 2.8, 0.90, TreeKind::Bush),
        (-4.8, 6.4, 0.82, TreeKind::Bush),
        (0.6, -5.2, 0.92, TreeKind::Bush),
    ];

    for (idx, (x, z, scale, kind)) in placements.into_iter().enumerate() {
        if g.terrain.height_at(x, z) < WATER_LEVEL + 0.08 {
            continue;
        }
        let id = g.alloc_id();
        g.trees.push(Tree {
            id,
            x,
            z,
            scale,
            kind,
            seed: (idx as u32 + 1).wrapping_mul(1013) + 17,
        });
    }
}

/// Automatically clears trees/bushes that collide with newly placed buildings or walls.
pub fn clear_colliding_trees(g: &mut GladeState) -> bool {
    let before = g.trees.len();
    let buildings = g.buildings.clone();
    let walls = g.walls.clone();
    g.trees.retain(|t| {
        if inside_any_building(&buildings, t.x, t.z) {
            return false;
        }
        for b in &buildings {
            let clearance = if t.kind == TreeKind::Bush { 0.35 } else { 0.85 };
            if crate::reformation::building_signed_dist(b, t.x, t.z) < clearance {
                return false;
            }
        }
        for c in &walls {
            let clearance = if c.is_fence { 0.45 } else { 0.72 };
            if c.points
                .windows(2)
                .any(|seg| dist_to_segment([t.x, t.z], seg[0], seg[1]) < clearance)
            {
                return false;
            }
        }
        true
    });
    g.trees.len() != before
}
