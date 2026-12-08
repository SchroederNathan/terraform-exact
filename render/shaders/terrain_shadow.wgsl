// Shadow pass for GPU-displaced terrain so sculpted hills cast accurate shadows.
@group(1) @binding(0) var<uniform> light: mat4x4<f32>;

@vertex fn terrain_shadow(
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @builtin(instance_index) i: u32,
) -> @builtin(position) vec4<f32> {
    var v = instance_transform(p, n, i, vec4<f32>(1.0));
    let sample = terrain_sample(v.world.x, v.world.z);
    v.world.y = max(sample.x, glade.env_params.x);
    return light * vec4<f32>(v.world, 1.0);
}
