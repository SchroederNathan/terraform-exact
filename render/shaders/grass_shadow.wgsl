// Lightweight shadow pass for grass (collapsed off-screen so thin blades receive crisp
// shadows from cottages/walls/trees without noisy self-shadow acne or GPU shadow overhead).
@group(1) @binding(0) var<uniform> light: mat4x4<f32>;

@vertex fn grass_shadow(
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @builtin(instance_index) i: u32,
) -> @builtin(position) vec4<f32> {
    let v = instance_transform(p, n, i, vec4<f32>(1.0));
    let _keep = terrain_sample(v.world.x, v.world.z).x + glade.time_world.x * 0.0;
    return light * vec4<f32>(v.world.x, -9999.0 + _keep * 0.0, v.world.z, 1.0);
}
