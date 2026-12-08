// Dense, thin, curved realistic grass blades riding the live GPU terrain heightfield,
// swaying in multi-octave travelling wind waves, receiving full sun + cloud shadows,
// and parting cleanly around buildings, walls, fences, paths, and ponds.

struct GrassOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
}

@vertex fn grass_vs(
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @builtin(instance_index) i: u32,
) -> GrassOut {
    let draw = draw_instance(i);
    let slot = draw.transform;
    let base = pose(slot).p;

    let patch_size = 2.25;
    let root_lx = (color.r - 0.5) * patch_size;
    let root_lz = (color.g - 0.5) * patch_size;
    let root_wx = base.x + root_lx;
    let root_wz = base.z + root_lz;

    let field = terrain_sample(root_wx, root_wz);
    let ground_y = field.x;
    let clear_density = field.y;

    // Hide grass cleanly under buildings, walls, paths, ponds, or steep rocky cliffs.
    let tn = terrain_normal(root_wx, root_wz);
    let slope_ok = smoothstep(0.68, 0.86, tn.y);
    let blade_scale = clamp(clear_density, 0.0, 1.32) * slope_ok;

    // Gentle distance fade near the far edge of the meadow so edges never pop harshly.
    let t_h = uv.x;
    let blade_hash = uv.y;

    if blade_scale < 0.04 {
        let collapsed = vec3<f32>(root_wx, ground_y - 0.5, root_wz);
        return GrassOut(frame.view_proj * vec4<f32>(collapsed, 1.0), collapsed, vec3<f32>(0.0, 1.0, 0.0), uv, color);
    }

    // Local blade displacement relative to its root, scaled by density (taller tufts near wall borders!).
    let local_dx = (p.x - root_lx) * (0.7 + 0.3 * blade_scale);
    let local_dz = (p.z - root_lz) * (0.7 + 0.3 * blade_scale);
    let local_y = p.y * blade_scale;

    // Flowing travelling meadow wind + per-blade high-frequency tip flutter.
    let gust = wind_gust(root_wx, root_wz);
    let flutter_phase = glade.time_world.x * (3.6 + blade_hash * 2.4) + blade_hash * 31.4;
    let flutter = vec2<f32>(sin(flutter_phase), cos(flutter_phase * 0.83)) * 0.055 * glade.time_world.y;
    let bend_dir = gust * (0.18 + 0.14 * color.a) + flutter;

    // Subtle tactile parting away from active sculpt/build brush cursor!
    var push = vec2<f32>(0.0, 0.0);
    if glade.brush.w > 0.5 {
        let to_blade = vec2<f32>(root_wx - glade.brush.x, root_wz - glade.brush.y);
        let d = length(to_blade);
        let r = glade.brush.z;
        if d < r && d > 0.01 {
            let amt = (1.0 - d / r) * select(0.14, 0.28, glade.brush.w > 1.5);
            push = (to_blade / d) * amt;
        }
    }

    let bend = (bend_dir + push) * (t_h * t_h);
    let droop = min(length(bend) * 0.38, local_y * 0.42);

    let world = vec3<f32>(
        root_wx + local_dx + bend.x,
        ground_y + local_y - droop - 0.02,
        root_wz + local_dz + bend.y,
    );

    // Tilt blade normal smoothly with terrain slope + wind lean.
    let bent_n = normalize(mix(n, tn, 0.45) + vec3<f32>(bend.x * 0.65, 0.2, bend.y * 0.65));
    return GrassOut(
        frame.view_proj * vec4<f32>(world, 1.0),
        world,
        bent_n,
        uv,
        vec4<f32>(blade_scale, blade_hash, color.a, length(gust)),
    );
}

@fragment fn grass_fs(v: GrassOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let t_h = v.uv.x;
    let blade_hash = v.uv.y;
    let blade_scale = v.color.x;
    let wind_mag = v.color.w;

    var n = normalize(select(-v.normal, v.normal, front));
    // Blend upward toward terrain-up at tips so meadow reads softly without harsh faceted flickering.
    n = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), 0.35 + 0.25 * t_h));

    let sun_dir = normalize(-frame.sun_direction_illuminance.xyz);
    let sun_col = frame.sun_color_count.xyz * frame.sun_direction_illuminance.w;
    let view_dir = view_direction(v.world);

    // Rich Tiny Glade meadow palette: deep mossy roots -> vibrant lush emerald -> warm sunlit tips.
    let patch_n = glade_noise2(v.world.xz * 0.16);
    let root_col = vec3<f32>(0.036, 0.14, 0.032);
    let mid_col = mix(vec3<f32>(0.095, 0.34, 0.052), vec3<f32>(0.175, 0.42, 0.068), patch_n);
    let tip_col = mix(vec3<f32>(0.26, 0.56, 0.092), vec3<f32>(0.42, 0.65, 0.125), blade_hash * 0.5 + patch_n * 0.5);

    var albedo = mix(root_col, mid_col, smoothstep(0.0, 0.46, t_h));
    albedo = mix(albedo, tip_col, smoothstep(0.40, 1.0, t_h));

    // Delicate wildflowers blooming on ~4.5% of tall meadow tips (daisies, buttercups, poppies, lavender).
    if blade_hash > 0.952 && blade_scale > 0.72 && t_h > 0.74 {
        let f_pick = fract(blade_hash * 137.3);
        var flower = vec3<f32>(0.96, 0.94, 0.86); // daisy white
        if f_pick < 0.30 {
            flower = vec3<f32>(0.98, 0.78, 0.14); // buttercup gold
        } else if f_pick < 0.52 {
            flower = vec3<f32>(0.88, 0.26, 0.22); // meadow poppy
        } else if f_pick < 0.74 {
            flower = vec3<f32>(0.64, 0.48, 0.92); // soft lavender
        }
        albedo = mix(albedo, flower, smoothstep(0.74, 0.92, t_h));
    }

    // Subtle wind-wave sheen highlight as gusts ripple across the meadow!
    albedo *= 1.0 + wind_mag * 0.11 * t_h;

    let shad = sun_shadow(v.world, n) * cloud_shadow(v.world.x, v.world.z);
    // Soft wrapped diffuse so thin grass blades stay lush and never crush to black.
    let ndl = clamp((dot(n, sun_dir) + 0.35) / 1.35, 0.0, 1.0);
    let root_ao = mix(0.44, 1.0, smoothstep(0.0, 0.65, t_h));

    // Warm sunlit subsurface translucency when looking toward the sun!
    let back_dot = pow(clamp(dot(-view_dir, sun_dir), 0.0, 1.0), 3.0);
    let sss = sun_col * back_dot * t_h * shad * 0.24 * vec3<f32>(0.72, 0.95, 0.25);

    let env_light = (environment(n.y) * frame.zenith_ambient.w * 0.92) + vec3<f32>(0.05, 0.08, 0.06);
    let direct = sun_col * ndl * shad / 3.14159265;
    let lit = (albedo * (env_light + direct) + sss) * root_ao;

    return vec4<f32>(height_fog(lit, v.world), 1.0);
}
