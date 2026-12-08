// Real-time GPU-displaced painterly storybook terrain + crystalline refracted pond water
// + Voronoi mossy cobblestone paths + cliff ledges + soft ground brush ring.

struct TerrainOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) true_h: f32,
}

@vertex fn terrain_vs(
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(3) color: vec4<f32>,
    @builtin(instance_index) i: u32,
) -> TerrainOut {
    var v = instance_transform(p, n, i, color);
    let sample = terrain_sample(v.world.x, v.world.z);
    let true_h = sample.x;
    let water_y = glade.env_params.x;
    let surface_y = max(true_h, water_y);
    v.world.y = surface_y;
    let tn = terrain_normal(v.world.x, v.world.z);
    v.normal = select(tn, vec3<f32>(0.0, 1.0, 0.0), true_h < water_y);
    v.clip = frame.view_proj * vec4<f32>(v.world, 1.0);
    return TerrainOut(v.clip, v.world, v.normal, true_h);
}

fn voronoi_cobble(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    var d1 = 8.0;
    var d2 = 8.0;
    var id = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let cell = i + vec2<f32>(f32(dx), f32(dy));
            let rx = glade_hash2(cell);
            let ry = glade_hash2(cell + vec2<f32>(17.3, 31.7));
            let pt = vec2<f32>(f32(dx), f32(dy)) + 0.14 + 0.72 * vec2<f32>(rx, ry);
            let d = length(f - pt);
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = glade_hash2(cell + vec2<f32>(53.1, 11.9));
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    return vec3<f32>(d1, d2 - d1, id);
}

@fragment fn terrain_fs(v: TerrainOut) -> @location(0) vec4<f32> {
    let wx = v.world.x;
    let wz = v.world.z;
    let water_y = glade.env_params.x;
    let t = glade.time_world.x;
    let sample = terrain_sample(wx, wz);
    let true_h = sample.x;
    let path_mask = sample.z;
    let sun_dir = normalize(-frame.sun_direction_illuminance.xyz);
    let sun_col = frame.sun_color_count.xyz * frame.sun_direction_illuminance.w;
    let view_dir = view_direction(v.world);
    let c_shade = cloud_shadow(wx, wz);

    // Check if fragment lies on the crystalline pond water surface.
    let water_depth = water_y - true_h;
    if water_depth > 0.002 {
        // Animated capillary ripples.
        let wp1 = vec2<f32>(wx, wz) * 1.9 + vec2<f32>(t * 0.35, t * 0.22);
        let wp2 = vec2<f32>(wx, wz) * 3.4 - vec2<f32>(t * 0.28, -t * 0.41);
        let r1 = glade_noise2(wp1) - 0.5;
        let r2 = glade_noise2(wp2) - 0.5;
        let wn = normalize(vec3<f32>((r1 * 0.09 + r2 * 0.06), 1.0, (r2 * 0.09 - r1 * 0.06)));

        // Refracted pond bed with pebbles and soft sunlit caustics.
        let bed_uv = vec2<f32>(wx, wz) * 2.2 + wn.xz * 0.45;
        let peb = glade_noise2(bed_uv * 2.5);
        let bed_col = mix(vec3<f32>(0.24, 0.21, 0.14), vec3<f32>(0.11, 0.16, 0.14), clamp(water_depth * 0.8, 0.0, 1.0)) * (0.85 + 0.3 * peb);
        let caust1 = glade_noise2(vec2<f32>(wx, wz) * 2.8 + vec2<f32>(t * 0.5, t * 0.3));
        let caust2 = glade_noise2(vec2<f32>(wx, wz) * 3.1 - vec2<f32>(t * 0.35, -t * 0.45));
        let caustic = pow(clamp(caust1 * caust2 * 2.3, 0.0, 1.0), 3.0) * 0.65 * exp(-water_depth * 0.9);

        let shallow_col = vec3<f32>(0.12, 0.36, 0.35);
        let deep_col = vec3<f32>(0.03, 0.14, 0.21);
        let absorb = 1.0 - exp(-water_depth * 1.45);
        var water_rgb = mix(bed_col + caustic * sun_col * 0.12, mix(shallow_col, deep_col, clamp(water_depth * 0.75, 0.0, 1.0)), clamp(absorb * 0.82 + 0.12, 0.0, 0.94));

        // Fresnel sky reflection & sparkling sun specular.
        let ndv = clamp(dot(wn, view_dir), 0.0, 1.0);
        let fresnel = 0.04 + 0.92 * pow(1.0 - ndv, 4.2);
        let refl = reflect(-view_dir, wn);
        let sky_refl = mix(frame.horizon_disc.xyz, frame.zenith_ambient.xyz, clamp(refl.y * 1.2, 0.0, 1.0));
        let half_v = normalize(sun_dir + view_dir);
        let spec = pow(max(dot(wn, half_v), 0.0), 140.0) * 1.6;
        let shad = sun_shadow(v.world, wn) * c_shade;

        let lit_base = water_rgb * (environment(0.6) * 0.75 + sun_col * max(dot(wn, sun_dir), 0.0) * shad / 3.14159);
        var col = mix(lit_base, sky_refl * 0.92, clamp(fresnel * 0.85, 0.0, 0.88)) + sun_col * spec * shad * 0.32;

        // Soft shoreline foam ring where water laps against the bank.
        let foam_wave = sin(water_depth * 36.0 - t * 2.8) * 0.5 + 0.5;
        let foam = (1.0 - smoothstep(0.0, 0.14, water_depth)) * (0.45 + 0.4 * foam_wave);
        col = mix(col, vec3<f32>(0.85, 0.90, 0.88) * (0.45 + 0.25 * max(dot(wn, sun_dir), 0.0)), foam * 0.65);

        return vec4<f32>(height_fog(col, v.world), 1.0);
    }

    // Solid land shading: smooth analytical normal + fine procedural micro-relief.
    let base_n = terrain_normal(wx, wz);
    let n_macro = glade_noise2(vec2<f32>(wx, wz) * 0.18);
    let n_mid = glade_noise2(vec2<f32>(wx, wz) * 0.72 + vec2<f32>(3.1, 7.4));
    let n_fine = glade_noise2(vec2<f32>(wx, wz) * 3.8);

    // Lush painterly meadow turf palette (rich sunlit yellow-greens + cool mossy olive patches).
    let grass_sun = vec3<f32>(0.16, 0.34, 0.065);
    let grass_rich = vec3<f32>(0.085, 0.23, 0.048);
    let grass_moss = vec3<f32>(0.11, 0.19, 0.062);
    var albedo = mix(grass_rich, grass_sun, smoothstep(0.28, 0.75, n_macro * 0.65 + n_mid * 0.35));
    albedo = mix(albedo, grass_moss, smoothstep(0.55, 0.88, n_mid) * 0.45);
    albedo *= 0.88 + 0.24 * n_fine;

    // Warm sandy / pebbly earth along pond shoreline.
    let shore = 1.0 - smoothstep(water_y + 0.01, water_y + 0.42, true_h);
    let shore_col = mix(vec3<f32>(0.29, 0.23, 0.14), vec3<f32>(0.19, 0.15, 0.09), 1.0 - smoothstep(water_y, water_y + 0.14, true_h)) * (0.85 + 0.25 * n_fine);
    albedo = mix(albedo, shore_col, shore * 0.88);

    // Exposed warm sandstone/limestone cliff rock on steep sculpted slopes.
    let slope = 1.0 - base_n.y;
    let cliff = smoothstep(0.16, 0.36, slope + (n_mid - 0.5) * 0.08);
    let strata = sin(true_h * 4.8 + n_mid * 2.5) * 0.5 + 0.5;
    let cliff_col = mix(vec3<f32>(0.24, 0.21, 0.17), vec3<f32>(0.36, 0.32, 0.26), strata) * (0.85 + 0.25 * n_fine);
    albedo = mix(albedo, cliff_col, cliff);

    // Organic Voronoi mossy cobblestone path blending.
    var n = base_n;
    if path_mask > 0.04 {
        let warp = vec2<f32>(glade_noise2(vec2<f32>(wx, wz) * 1.4), glade_noise2(vec2<f32>(wx, wz) * 1.4 + 9.2)) * 0.18;
        let vor = voronoi_cobble(vec2<f32>(wx, wz) * 1.75 + warp);
        let stone_mask = smoothstep(0.06, 0.21, vor.y - vor.x * 0.1);
        let stone_tone = mix(vec3<f32>(0.33, 0.29, 0.23), vec3<f32>(0.47, 0.42, 0.34), vor.z) * (0.86 + 0.26 * n_fine);
        let earth_mortar = vec3<f32>(0.18, 0.15, 0.10);
        let cobble_col = mix(earth_mortar, stone_tone, stone_mask);
        let p_blend = smoothstep(0.08, 0.68, path_mask);
        albedo = mix(albedo, cobble_col, p_blend * 0.92);
        // Subtle raised bevel normal on cobblestones.
        n = normalize(n + vec3<f32>((n_fine - 0.5) * 0.16 * stone_mask * p_blend, 0.0, (n_mid - 0.5) * 0.16 * stone_mask * p_blend));
    }

    // Lighting: Engine SH/environment sky + crisp cascaded sun shadows + synced cloud shadow + warm rim fill.
    let shad = sun_shadow(v.world, n) * c_shade;
    let ndl = max(dot(n, sun_dir), 0.0);
    let fill_dir = normalize(-frame.fill_direction_illuminance.xyz);
    let fill_col = frame.fill_color.xyz * frame.fill_direction_illuminance.w;
    let env_light = environment(n.y) * frame.zenith_ambient.w * 0.72;
    let direct = sun_col * ndl * shad / 3.14159265;
    let fill = fill_col * max(dot(n, fill_dir), 0.0) * 0.32 / 3.14159265;
    var col = albedo * (env_light + direct + fill);

    // Soft tactile ground brush ring when hovering or sculpting.
    let b_active = glade.brush.w;
    if b_active > 0.5 {
        let d = length(vec2<f32>(wx - glade.brush.x, wz - glade.brush.y));
        let r = glade.brush.z;
        let ring = smoothstep(r - 0.14, r - 0.04, d) * (1.0 - smoothstep(r - 0.02, r + 0.08, d));
        let inner = (1.0 - smoothstep(0.0, r, d)) * select(0.05, 0.11, b_active > 1.5);
        let ring_col = select(vec3<f32>(1.0, 0.94, 0.74), vec3<f32>(1.0, 0.78, 0.38), b_active > 1.5);
        col = mix(col, ring_col, clamp(ring * 0.65 + inner, 0.0, 0.75));
    }

    return vec4<f32>(height_fog(col, v.world), 1.0);
}
