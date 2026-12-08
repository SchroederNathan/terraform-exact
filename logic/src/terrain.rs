use exact_game::asset::{MaterialData, MeshData, Model, Node};
use exact_game::{math, Vec3};

use crate::types::{Building, TerrainField, WallChain, GRID_N, WATER_LEVEL, WORLD_HALF, WORLD_SIZE};

const MIN_HEIGHT: f32 = -2.2;
const MAX_HEIGHT: f32 = 7.2;

impl TerrainField {
    pub fn flat() -> Self {
        let len = GRID_N * GRID_N;
        Self {
            heights: vec![0.15; len],
            paths: vec![0.0; len],
            clear: vec![1.0; len],
        }
    }

    pub fn starter_meadow() -> Self {
        let mut field = Self::flat();
        for gz in 0..GRID_N {
            for gx in 0..GRID_N {
                let (x, z) = grid_to_world(gx, gz);
                let r = math::hypot(x, z);
                // Gentle rolling storybook hills around a welcoming central knoll and sunlit meadow.
                let knoll = 1.05 * math::exp(-((x + 3.2) * (x + 3.2) + (z + 2.4) * (z + 2.4)) / 52.0);
                let ridge = 1.75 * math::exp(-((x - 9.5) * (x - 9.5) + (z + 10.0) * (z + 10.0)) / 78.0);
                let hill2 = 1.35 * math::exp(-((x + 12.5) * (x + 12.5) + (z - 8.5) * (z - 8.5)) / 72.0);
                let rim = 0.9 * math::smoothstep(16.0, 25.5, r)
                    * (0.65 + 0.35 * math::sin(x * 0.22) * math::cos(z * 0.22));
                let undulation = 0.22 * math::sin(x * 0.19 + 0.7) * math::cos(z * 0.17 - 0.4)
                    + 0.10 * math::sin(x * 0.41 - z * 0.33);
                // Cozy sunlit pond basin on the southeast side of the cottage.
                let pond_dx = (x - 5.2) * 0.92;
                let pond_dz = (z - 4.4) * 1.15;
                let pond = 1.48 * math::exp(-(pond_dx * pond_dx + pond_dz * pond_dz) / 14.0);
                let h = (0.18 + knoll + ridge + hill2 + rim + undulation - pond).clamp(MIN_HEIGHT, MAX_HEIGHT);
                field.heights[gz * GRID_N + gx] = h;
            }
        }
        field
    }

    #[inline]
    pub fn idx(gx: usize, gz: usize) -> usize {
        gz * GRID_N + gx
    }

    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        sample_bilinear(&self.heights, x, z)
    }

    pub fn path_at(&self, x: f32, z: f32) -> f32 {
        sample_bilinear(&self.paths, x, z)
    }

    pub fn clear_at(&self, x: f32, z: f32) -> f32 {
        sample_bilinear(&self.clear, x, z)
    }

    pub fn normal_at(&self, x: f32, z: f32) -> Vec3 {
        let eps = WORLD_SIZE / (GRID_N as f32 - 1.0);
        let hl = self.height_at(x - eps, z);
        let hr = self.height_at(x + eps, z);
        let hd = self.height_at(x, z - eps);
        let hu = self.height_at(x, z + eps);
        Vec3::new(hl - hr, 2.0 * eps, hd - hu).normalize()
    }

    /// Smoothly sculpt terrain up (delta > 0) or down (delta < 0) using a cosine bell brush.
    pub fn sculpt(&mut self, cx: f32, cz: f32, radius: f32, rate: f32, dt: f32) -> bool {
        let r = radius.max(0.8);
        let cell = WORLD_SIZE / (GRID_N as f32 - 1.0);
        let min_gx = world_to_grid_clamped(cx - r);
        let max_gx = world_to_grid_clamped(cx + r);
        let min_gz = world_to_grid_clamped(cz - r);
        let max_gz = world_to_grid_clamped(cz + r);
        let mut changed = false;
        let center_h = self.height_at(cx, cz);

        for gz in min_gz..=max_gz {
            for gx in min_gx..=max_gx {
                // Keep outer 1-cell border gently anchored above water so the pond never leaks off the edge.
                if gx == 0 || gz == 0 || gx + 1 == GRID_N || gz + 1 == GRID_N {
                    continue;
                }
                let (wx, wz) = grid_to_world(gx, gz);
                let dist = math::hypot(wx - cx, wz - cz);
                if dist >= r {
                    continue;
                }
                let t = 1.0 - dist / r;
                let falloff = t * t * (3.0 - 2.0 * t);
                let i = Self::idx(gx, gz);
                let old = self.heights[i];
                // Subtle terrace smoothing toward center height as hills rise so plateaus stay organic.
                let smooth_pull = if rate > 0.0 {
                    (center_h - old) * 0.14 * falloff * dt
                } else {
                    0.0
                };
                let next = (old + rate * falloff * dt + smooth_pull).clamp(MIN_HEIGHT, MAX_HEIGHT);
                if (next - old).abs() > 1e-5 {
                    self.heights[i] = next;
                    changed = true;
                }
            }
        }
        let _ = cell;
        changed
    }

    /// Stamp a cobblestone path segment between `a` and `b` with soft feathered edges.
    pub fn paint_path_segment(&mut self, a: [f32; 2], b: [f32; 2], radius: f32, erase: bool) -> bool {
        let r = radius.max(0.65);
        let min_x = a[0].min(b[0]) - r - 0.7;
        let max_x = a[0].max(b[0]) + r + 0.7;
        let min_z = a[1].min(b[1]) - r - 0.7;
        let max_z = a[1].max(b[1]) + r + 0.7;
        let min_gx = world_to_grid_clamped(min_x);
        let max_gx = world_to_grid_clamped(max_x);
        let min_gz = world_to_grid_clamped(min_z);
        let max_gz = world_to_grid_clamped(max_z);
        let mut changed = false;

        for gz in min_gz..=max_gz {
            for gx in min_gx..=max_gx {
                let (wx, wz) = grid_to_world(gx, gz);
                let d = dist_to_segment([wx, wz], a, b);
                if d >= r + 0.5 {
                    continue;
                }
                let strength = 1.0 - math::smoothstep(r * 0.45, r + 0.45, d);
                let i = Self::idx(gx, gz);
                let old = self.paths[i];
                let next = if erase {
                    (old - strength).clamp(0.0, 1.0)
                } else {
                    old.max(strength).clamp(0.0, 1.0)
                };
                if (next - old).abs() > 1e-4 {
                    self.paths[i] = next;
                    changed = true;
                }
            }
        }
        changed
    }

    /// Recomputes grass density/clear mask:
    /// - 0.0 under buildings, walls, cobblestone paths, and submerged pond floor
    /// - 1.0 across open meadow
    /// - up to 1.28 right outside masonry/fence borders for taller storybook tufts!
    pub fn recompute_clear_mask(&mut self, buildings: &[Building], walls: &[WallChain]) {
        for gz in 0..GRID_N {
            for gx in 0..GRID_N {
                let (wx, wz) = grid_to_world(gx, gz);
                let i = Self::idx(gx, gz);
                let h = self.heights[i];
                let p = self.paths[i];

                // Clear underwater and gently feather near shoreline.
                let water_factor = math::smoothstep(WATER_LEVEL + 0.02, WATER_LEVEL + 0.34, h);
                let path_factor = 1.0 - math::smoothstep(0.18, 0.62, p);
                let mut density = water_factor * path_factor;

                let mut edge_boost = 0.0_f32;

                for b in buildings {
                    let dx = wx - b.x;
                    let dz = wz - b.z;
                    let (s, c) = math::sin_cos(-b.yaw);
                    let lx = dx * c - dz * s;
                    let lz = dx * s + dz * c;
                    let signed = if b.round {
                        math::hypot(lx, lz) - b.half_w
                    } else {
                        (lx.abs() - b.half_w).max(lz.abs() - b.half_d)
                    };
                    if signed < 0.28 {
                        let clear_f = math::smoothstep(-0.08, 0.32, signed);
                        density *= clear_f;
                    } else if signed < 1.15 {
                        edge_boost = edge_boost.max((1.0 - (signed - 0.28) / 0.87) * 0.28);
                    }
                }

                for chain in walls {
                    let half_t = if chain.is_fence { 0.22 } else { 0.44 };
                    for seg in chain.points.windows(2) {
                        let d = dist_to_segment([wx, wz], seg[0], seg[1]);
                        if d < half_t + 0.25 {
                            let clear_f = math::smoothstep(half_t * 0.6, half_t + 0.25, d);
                            density *= clear_f;
                        } else if d < half_t + 0.95 {
                            edge_boost = edge_boost.max((1.0 - (d - half_t - 0.25) / 0.7) * 0.22);
                        }
                    }
                }

                // Slightly taper grass at the very outer terrain perimeter so edges stay soft.
                let border = (WORLD_HALF - wx.abs()).min(WORLD_HALF - wz.abs());
                let border_f = math::smoothstep(0.8, 3.5, border);
                self.clear[i] = (density * (1.0 + edge_boost) * border_f).clamp(0.0, 1.3);
            }
        }
    }

    /// Raymarch + binary refinement against the terrain heightfield.
    pub fn raycast(&self, origin: Vec3, dir: Vec3) -> Option<Vec3> {
        if dir.length_squared() < 1e-8 {
            return None;
        }
        let dir = dir.normalize();
        let mut t = 0.2_f32;
        let max_t = 120.0_f32;
        let step = 0.45_f32;
        let mut prev_t = t;
        let mut prev_above = true;

        while t <= max_t {
            let p = origin + dir * t;
            if p.x.abs() <= WORLD_HALF && p.z.abs() <= WORLD_HALF {
                let h = self.height_at(p.x, p.z);
                let above = p.y >= h;
                if !above && prev_above {
                    // Bisect for crisp sub-centimeter surface hit.
                    let mut lo = prev_t;
                    let mut hi = t;
                    for _ in 0..10 {
                        let mid = 0.5 * (lo + hi);
                        let mp = origin + dir * mid;
                        if mp.y >= self.height_at(mp.x, mp.z) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    let hit = origin + dir * (0.5 * (lo + hi));
                    return Some(Vec3::new(hit.x, self.height_at(hit.x, hit.z), hit.z));
                }
                prev_above = above;
            }
            prev_t = t;
            t += step;
        }

        // Fallback plane intersection if clicking near horizon inside glade bounds.
        if dir.y.abs() > 1e-4 {
            let plane_t = (0.15 - origin.y) / dir.y;
            if plane_t > 0.0 && plane_t < max_t {
                let p = origin + dir * plane_t;
                if p.x.abs() <= WORLD_HALF && p.z.abs() <= WORLD_HALF {
                    return Some(Vec3::new(p.x, self.height_at(p.x, p.z), p.z));
                }
            }
        }
        None
    }

    /// Packs the terrain field into RGBA f32 pixels for upload to the GPU terrain texture:
    /// R = height, G = grass_clear_density, B = path_mask, A = slope/shore_wetness.
    pub fn pack_gpu_rgba32f(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(GRID_N * GRID_N * 4);
        for gz in 0..GRID_N {
            for gx in 0..GRID_N {
                let i = Self::idx(gx, gz);
                let h = self.heights[i];
                let clear = self.clear[i];
                let path = self.paths[i];
                let wet = 1.0 - math::smoothstep(WATER_LEVEL - 0.1, WATER_LEVEL + 0.45, h);
                out.push(h);
                out.push(clear);
                out.push(path);
                out.push(wet);
            }
        }
        out
    }
}

#[inline]
pub fn grid_to_world(gx: usize, gz: usize) -> (f32, f32) {
    let u = gx as f32 / (GRID_N as f32 - 1.0);
    let v = gz as f32 / (GRID_N as f32 - 1.0);
    (-WORLD_HALF + u * WORLD_SIZE, -WORLD_HALF + v * WORLD_SIZE)
}

#[inline]
pub fn world_to_grid_clamped(coord: f32) -> usize {
    let u = ((coord + WORLD_HALF) / WORLD_SIZE).clamp(0.0, 1.0);
    (u * (GRID_N as f32 - 1.0)) as usize
}

fn sample_bilinear(grid: &[f32], x: f32, z: f32) -> f32 {
    if grid.len() != GRID_N * GRID_N {
        return 0.0;
    }
    let u = ((x + WORLD_HALF) / WORLD_SIZE).clamp(0.0, 1.0) * (GRID_N as f32 - 1.0);
    let v = ((z + WORLD_HALF) / WORLD_SIZE).clamp(0.0, 1.0) * (GRID_N as f32 - 1.0);
    let x0 = (math::floor(u) as usize).min(GRID_N - 1);
    let z0 = (math::floor(v) as usize).min(GRID_N - 1);
    let x1 = (x0 + 1).min(GRID_N - 1);
    let z1 = (z0 + 1).min(GRID_N - 1);
    let fx = u - x0 as f32;
    let fz = v - z0 as f32;
    let h00 = grid[z0 * GRID_N + x0];
    let h10 = grid[z0 * GRID_N + x1];
    let h01 = grid[z1 * GRID_N + x0];
    let h11 = grid[z1 * GRID_N + x1];
    let hx0 = h00 + (h10 - h00) * fx;
    let hx1 = h01 + (h11 - h01) * fx;
    hx0 + (hx1 - hx0) * fz
}

pub fn dist_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let abz = b[1] - a[1];
    let len2 = abx * abx + abz * abz;
    if len2 < 1e-6 {
        return math::hypot(p[0] - a[0], p[1] - a[1]);
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * abz) / len2).clamp(0.0, 1.0);
    let qx = a[0] + abx * t;
    let qz = a[1] + abz * t;
    math::hypot(p[0] - qx, p[1] - qz)
}

/// Generates the immutable base terrain grid mesh (`terrain.model`) displaced on the GPU
/// by `terrain_forward.wgsl` and `terrain_shadow.wgsl` using our live terrain heightfield.
pub fn build_terrain_model() -> Model {
    let segs: usize = 96;
    let verts = (segs + 1) * (segs + 1);
    let mut positions = Vec::with_capacity(verts * 3);
    let mut normals = Vec::with_capacity(verts * 3);
    let mut uvs = Vec::with_capacity(verts * 2);
    let mut colors = Vec::with_capacity(verts * 4);
    let mut indices = Vec::with_capacity(segs * segs * 6);

    for gz in 0..=segs {
        let v = gz as f32 / segs as f32;
        let z = -WORLD_HALF + v * WORLD_SIZE;
        for gx in 0..=segs {
            let u = gx as f32 / segs as f32;
            let x = -WORLD_HALF + u * WORLD_SIZE;
            positions.extend_from_slice(&[x, 0.0, z]);
            normals.extend_from_slice(&[0.0, 1.0, 0.0]);
            uvs.extend_from_slice(&[u, v]);
            colors.extend_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }

    for gz in 0..segs {
        for gx in 0..segs {
            let i00 = (gz * (segs + 1) + gx) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + (segs + 1) as u32;
            let i11 = i01 + 1;
            // Counter-clockwise upward-facing winding (+Y normal).
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }

    let bounds = [-WORLD_HALF - 1.0, -4.0, -WORLD_HALF - 1.0, WORLD_HALF + 1.0, 10.0, WORLD_HALF + 1.0];
    let mesh = MeshData {
        positions,
        normals,
        uvs,
        colors,
        indices,
        bounds,
        ..Default::default()
    };

    Model {
        bounds,
        meshes: vec![mesh],
        materials: vec![MaterialData {
            name: "terrain".into(),
            base_color: [0.35, 0.55, 0.25, 1.0],
            metallic: 0.0,
            roughness: 0.92,
            ..Default::default()
        }],
        nodes: vec![Node {
            mesh: Some(0),
            ..Default::default()
        }],
        ..Default::default()
    }
}
