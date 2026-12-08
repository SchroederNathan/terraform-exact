use exact_game::asset::{MaterialData, MeshData, Model, Node};
use exact_game::{math, Transform, World};

pub const GRASS_PATCH_SIZE: f32 = 2.25;
pub const GRASS_GRID_COUNT: i32 = 18;
const BLADES_PER_PATCH: usize = 324;

fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00ff_ffff) as f32 / 16_777_216.0
}

/// Builds one 2.4m x 2.4m patch containing 256 thin, curved, tapered 3-segment grass blades.
/// Rendered in a single instanced draw call across the entire glade (~83,000 individual blades).
pub fn build_grass_patch_model() -> Model {
    let verts_per_blade = 7;
    let tris_per_blade = 5;
    let mut positions = Vec::with_capacity(BLADES_PER_PATCH * verts_per_blade * 3);
    let mut normals = Vec::with_capacity(BLADES_PER_PATCH * verts_per_blade * 3);
    let mut uvs = Vec::with_capacity(BLADES_PER_PATCH * verts_per_blade * 2);
    let mut colors = Vec::with_capacity(BLADES_PER_PATCH * verts_per_blade * 4);
    let mut indices = Vec::with_capacity(BLADES_PER_PATCH * tris_per_blade * 3);

    // 18x18 jittered stratified grid inside the patch for ultra-dense lush coverage with zero clumping seams.
    let sub = 18usize;
    let cell = GRASS_PATCH_SIZE / sub as f32;
    let half = GRASS_PATCH_SIZE * 0.5;

    for i in 0..BLADES_PER_PATCH {
        let gx = i % sub;
        let gz = i / sub;
        let s0 = (i as u32).wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let jx = hash_u32(s0);
        let jz = hash_u32(s0.wrapping_add(17));
        let angle_h = hash_u32(s0.wrapping_add(53));
        let height_h = hash_u32(s0.wrapping_add(101));
        let lean_h = hash_u32(s0.wrapping_add(157));
        let blade_hash = hash_u32(s0.wrapping_add(223));

        let rx = -half + (gx as f32 + 0.08 + jx * 0.84) * cell;
        let rz = -half + (gz as f32 + 0.08 + jz * 0.84) * cell;
        let angle = angle_h * std::f32::consts::TAU;
        let (sa, ca) = math::sin_cos(angle);
        // Right vector (blade width axis) and forward vector (arch direction).
        let right_x = ca;
        let right_z = -sa;
        let fwd_x = sa;
        let fwd_z = ca;

        let blade_h = 0.34 + height_h * 0.38;
        let lean = 0.06 + lean_h * 0.13;
        // Thin realistic blade width (~3.2cm at base, razor tapered to tip).
        let base_hw = 0.014 + hash_u32(s0.wrapping_add(311)) * 0.008;

        // Pack blade root offset in color.rg (0..1 within patch) so all vertices of one blade
        // sample terrain height and exclusion mask at the exact same root position.
        let pack_rx = (rx / GRASS_PATCH_SIZE + 0.5).clamp(0.0, 1.0);
        let pack_rz = (rz / GRASS_PATCH_SIZE + 0.5).clamp(0.0, 1.0);
        let height_norm = ((blade_h - 0.34) / 0.38).clamp(0.0, 1.0);

        let base_vert = (positions.len() / 3) as u32;

        // 3 pairs of left/right vertices (t = 0.0, 0.36, 0.72) + 1 sharp tip vertex (t = 1.0).
        let levels: [(f32, f32); 3] = [
            (0.0, base_hw),
            (0.36, base_hw * 0.74),
            (0.72, base_hw * 0.38),
        ];
        for (t, hw) in levels {
            let y = blade_h * t;
            let arch = lean * t * t;
            let cx = rx + fwd_x * arch;
            let cz = rz + fwd_z * arch;

            // Curved V-fold normals so sunlight catches thin realistic blade highlights.
            let nlx = (fwd_x * 0.82 - right_x * 0.38).clamp(-1.0, 1.0);
            let nlz = (fwd_z * 0.82 - right_z * 0.38).clamp(-1.0, 1.0);
            let nrx = (fwd_x * 0.82 + right_x * 0.38).clamp(-1.0, 1.0);
            let nrz = (fwd_z * 0.82 + right_z * 0.38).clamp(-1.0, 1.0);
            let ny = 0.42 + 0.32 * t;

            // Left vertex
            positions.extend_from_slice(&[cx - right_x * hw, y, cz - right_z * hw]);
            normals.extend_from_slice(&[nlx, ny, nlz]);
            uvs.extend_from_slice(&[t, blade_hash]);
            colors.extend_from_slice(&[pack_rx, pack_rz, angle_h, height_norm]);

            // Right vertex
            positions.extend_from_slice(&[cx + right_x * hw, y, cz + right_z * hw]);
            normals.extend_from_slice(&[nrx, ny, nrz]);
            uvs.extend_from_slice(&[t, blade_hash]);
            colors.extend_from_slice(&[pack_rx, pack_rz, angle_h, height_norm]);
        }

        // Razor-pointed tip vertex
        let tip_x = rx + fwd_x * lean;
        let tip_z = rz + fwd_z * lean;
        positions.extend_from_slice(&[tip_x, blade_h, tip_z]);
        normals.extend_from_slice(&[fwd_x * 0.55, 0.83, fwd_z * 0.55]);
        uvs.extend_from_slice(&[1.0, blade_hash]);
        colors.extend_from_slice(&[pack_rx, pack_rz, angle_h, height_norm]);

        // 5 triangles per blade
        indices.extend_from_slice(&[
            base_vert,
            base_vert + 1,
            base_vert + 2,
            base_vert + 1,
            base_vert + 3,
            base_vert + 2,
            base_vert + 2,
            base_vert + 3,
            base_vert + 4,
            base_vert + 3,
            base_vert + 5,
            base_vert + 4,
            base_vert + 4,
            base_vert + 5,
            base_vert + 6,
        ]);
    }

    // Generous vertical bounds covering sculpted hills and valleys.
    let bounds = [-half - 0.5, -4.0, -half - 0.5, half + 0.5, 10.0, half + 0.5];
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
            name: "meadow_grass".into(),
            base_color: [0.22, 0.48, 0.12, 1.0],
            metallic: 0.0,
            roughness: 0.76,
            double_sided: true,
            ..Default::default()
        }],
        nodes: vec![Node {
            mesh: Some(0),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub fn spawn_grass_field(w: &mut World) {
    let mesh = w
        .generated_model("grass_patch.model", build_grass_patch_model())
        .expect("grass patch model");
    let offset = (GRASS_GRID_COUNT as f32 - 1.0) * 0.5 * GRASS_PATCH_SIZE;
    for gz in 0..GRASS_GRID_COUNT {
        for gx in 0..GRASS_GRID_COUNT {
            let x = gx as f32 * GRASS_PATCH_SIZE - offset;
            let z = gz as f32 * GRASS_PATCH_SIZE - offset;
            w.spawn((Transform::at(x, 0.0, z), mesh.clone()));
        }
    }
}
