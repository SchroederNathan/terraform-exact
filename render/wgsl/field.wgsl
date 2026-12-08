// Shared glade terrain field & wind uniform prelude for custom materials.
// Group 2 is game-owned and shared by forward and shadow passes.
struct GladeUniform {
    // x = wind_time, y = wind_strength, z = world_half, w = grid_n
    time_world: vec4<f32>,
    // x = water_level, y = time_mode (0..3), z = cloud_coverage, w = unused
    env_params: vec4<f32>,
    // x = brush_x, y = brush_z, z = brush_radius, w = brush_active (0=off, 1=hover, 2=down)
    brush: vec4<f32>,
}

@group(2) @binding(0) var<uniform> glade: GladeUniform;
@group(2) @binding(1) var terrain_field: texture_2d<f32>;

fn terrain_sample(wx: f32, wz: f32) -> vec4<f32> {
    let half = glade.time_world.z;
    let gn = glade.time_world.w;
    let max_i = i32(gn) - 1;
    let u = clamp((wx + half) / (half * 2.0), 0.0, 1.0) * (gn - 1.0);
    let v = clamp((wz + half) / (half * 2.0), 0.0, 1.0) * (gn - 1.0);
    let x0 = clamp(i32(floor(u)), 0, max_i);
    let z0 = clamp(i32(floor(v)), 0, max_i);
    let x1 = min(x0 + 1, max_i);
    let z1 = min(z0 + 1, max_i);
    let fx = u - f32(x0);
    let fz = v - f32(z0);
    let a = textureLoad(terrain_field, vec2<i32>(x0, z0), 0);
    let b = textureLoad(terrain_field, vec2<i32>(x1, z0), 0);
    let c = textureLoad(terrain_field, vec2<i32>(x0, z1), 0);
    let d = textureLoad(terrain_field, vec2<i32>(x1, z1), 0);
    return mix(mix(a, b, fx), mix(c, d, fx), fz);
}

fn terrain_normal(wx: f32, wz: f32) -> vec3<f32> {
    let eps = (glade.time_world.z * 2.0) / max(glade.time_world.w - 1.0, 1.0);
    let hl = terrain_sample(wx - eps, wz).x;
    let hr = terrain_sample(wx + eps, wz).x;
    let hd = terrain_sample(wx, wz - eps).x;
    let hu = terrain_sample(wx, wz + eps).x;
    return normalize(vec3<f32>(hl - hr, 2.0 * eps, hd - hu));
}

fn glade_hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn glade_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = glade_hash2(i);
    let b = glade_hash2(i + vec2<f32>(1.0, 0.0));
    let c = glade_hash2(i + vec2<f32>(0.0, 1.0));
    let d = glade_hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// Soft rolling cloud shadows synchronized with the volumetric sky clouds' wind drift.
fn cloud_shadow(wx: f32, wz: f32) -> f32 {
    let t = glade.time_world.x;
    let p = vec2<f32>(wx, wz) * 0.038 + vec2<f32>(t * 0.022, t * 0.011);
    let n1 = glade_noise2(p);
    let n2 = glade_noise2(p * 2.1 + vec2<f32>(4.3, -2.7));
    let cover = n1 * 0.65 + n2 * 0.35;
    let shade = smoothstep(0.46, 0.78, cover);
    return mix(1.0, 0.74, shade * glade.env_params.z);
}

// Smooth travelling wind gust vector across the glade.
fn wind_gust(wx: f32, wz: f32) -> vec2<f32> {
    let t = glade.time_world.x;
    let str = glade.time_world.y;
    let wave1 = sin(t * 1.65 - wx * 0.24 - wz * 0.16);
    let wave2 = sin(t * 2.75 - wx * 0.48 + wz * 0.31) * 0.45;
    let gust = (0.55 + 0.45 * wave1 + 0.25 * wave2) * str;
    return vec2<f32>(0.84, 0.54) * gust;
}
