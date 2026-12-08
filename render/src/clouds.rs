//! Deterministic 3D Perlin-Worley volumetric cloud noise texture builder (48^3 RGBA8).
//! Runs once on GPU device init in a few milliseconds and tiles seamlessly in all 3 axes.

pub const CLOUD_TEX_SIZE: u32 = 48;

fn hash3(ix: i32, iy: i32, iz: i32, seed: u32) -> f32 {
    let mut h = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add((iz as u32).wrapping_mul(2_147_483_647))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0x00ff_ffff) as f32 / 16_777_216.0
}

fn value3_tile(x: f32, y: f32, z: f32, period: i32, seed: u32) -> f32 {
    let px = x * period as f32;
    let py = y * period as f32;
    let pz = z * period as f32;
    let ix = px.floor() as i32;
    let iy = py.floor() as i32;
    let iz = pz.floor() as i32;
    let fx = px - ix as f32;
    let fy = py - iy as f32;
    let fz = pz - iz as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let sz = fz * fz * (3.0 - 2.0 * fz);

    let x0 = ix.rem_euclid(period);
    let y0 = iy.rem_euclid(period);
    let z0 = iz.rem_euclid(period);
    let x1 = (x0 + 1) % period;
    let y1 = (y0 + 1) % period;
    let z1 = (z0 + 1) % period;

    let c000 = hash3(x0, y0, z0, seed);
    let c100 = hash3(x1, y0, z0, seed);
    let c010 = hash3(x0, y1, z0, seed);
    let c110 = hash3(x1, y1, z0, seed);
    let c001 = hash3(x0, y0, z1, seed);
    let c101 = hash3(x1, y0, z1, seed);
    let c011 = hash3(x0, y1, z1, seed);
    let c111 = hash3(x1, y1, z1, seed);

    let x00 = c000 + (c100 - c000) * sx;
    let x10 = c010 + (c110 - c010) * sx;
    let x01 = c001 + (c101 - c001) * sx;
    let x11 = c011 + (c111 - c011) * sx;
    let y0v = x00 + (x10 - x00) * sy;
    let y1v = x01 + (x11 - x01) * sy;
    y0v + (y1v - y0v) * sz
}

fn worley3_tile(x: f32, y: f32, z: f32, cells: i32, seed: u32) -> f32 {
    let gx = x * cells as f32;
    let gy = y * cells as f32;
    let gz = z * cells as f32;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let iz = gz.floor() as i32;
    let mut min_d2 = 9.0_f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cx = (ix + dx).rem_euclid(cells);
                let cy = (iy + dy).rem_euclid(cells);
                let cz = (iz + dz).rem_euclid(cells);
                let rx = hash3(cx, cy, cz, seed);
                let ry = hash3(cx, cy, cz, seed + 37);
                let rz = hash3(cx, cy, cz, seed + 79);
                let px = (ix + dx) as f32 + rx;
                let py = (iy + dy) as f32 + ry;
                let pz = (iz + dz) as f32 + rz;
                let d2 = (gx - px).powi(2) + (gy - py).powi(2) + (gz - pz).powi(2);
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
        }
    }
    (1.0 - min_d2.sqrt()).clamp(0.0, 1.0)
}

fn fbm3(x: f32, y: f32, z: f32, base: i32, seed: u32) -> f32 {
    let a = value3_tile(x, y, z, base, seed) * 0.56;
    let b = value3_tile(x, y, z, base * 2, seed + 131) * 0.29;
    let c = value3_tile(x, y, z, base * 4, seed + 257) * 0.15;
    (a + b + c).clamp(0.0, 1.0)
}

/// Generates a seamless 48x48x48 RGBA8 3D texture:
/// R = billowing Perlin-Worley base shape, G = mid Worley puff lobes,
/// B = fine Worley wisps, A = smooth height-warp FBM.
pub fn build_cloud_volume_rgba8() -> Vec<u8> {
    let n = CLOUD_TEX_SIZE as usize;
    let mut data = vec![0u8; n * n * n * 4];
    let inv = 1.0 / n as f32;

    for z in 0..n {
        let fz = z as f32 * inv;
        for y in 0..n {
            let fy = y as f32 * inv;
            for x in 0..n {
                let fx = x as f32 * inv;
                let perlin = fbm3(fx, fy, fz, 4, 17);
                let w1 = worley3_tile(fx, fy, fz, 4, 41);
                let w2 = worley3_tile(fx, fy, fz, 8, 97);
                let w3 = worley3_tile(fx, fy, fz, 14, 173);

                // Iconic cumulus Perlin-Worley remap: soft fluffy domes with crisp curved edges.
                let shape = (perlin * 0.62 + w1 * 0.38).clamp(0.0, 1.0);
                let idx = ((z * n + y) * n + x) * 4;
                data[idx] = (shape * 255.0).round() as u8;
                data[idx + 1] = (w2 * 255.0).round() as u8;
                data[idx + 2] = (w3 * 255.0).round() as u8;
                data[idx + 3] = (perlin * 255.0).round() as u8;
            }
        }
    }
    data
}
