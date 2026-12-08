// Stylized storybook sky dome + crisp billowing 3D volumetric raymarched cumulus clouds
// with distinct sky breaks, Beer-Lambert self-shadowing, Henyey-Greenstein silver lining,
// powder multi-scattering, and Time-of-Day atmosphere harmonization.

struct GladeUniform {
    time_world: vec4<f32>,
    env_params: vec4<f32>,
    brush: vec4<f32>,
}

@group(1) @binding(0) var<uniform> glade: GladeUniform;
@group(1) @binding(1) var cloud_vol: texture_3d<f32>;
@group(1) @binding(2) var cloud_samp: sampler;

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex fn sky_vs(@builtin(vertex_index) i: u32) -> SkyOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return SkyOut(vec4<f32>(p, 1.0, 1.0), p);
}

fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 0.001);
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(denom, 1.5));
}

fn sky_hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(127.1, 311.7));
    let r = q + dot(q, q + 34.5);
    return fract(r.x * r.y);
}

fn sky_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = sky_hash2(i);
    let b = sky_hash2(i + vec2<f32>(1.0, 0.0));
    let c = sky_hash2(i + vec2<f32>(0.0, 1.0));
    let d = sky_hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn sample_cloud_density(pos: vec3<f32>, h_norm: f32) -> f32 {
    let t = glade.time_world.x;
    let drift = vec3<f32>(t * 0.95, 0.0, t * 0.38);
    let wp = pos + drift;

    // 2D macro cloud-island weather map tuned so 3-5 sculpted towering cumulus clouds
    // always frame the glade skyline with crisp clear-sky breaks between them!
    let w_uv = wp.xz * 0.0165 + vec2<f32>(1.45, -0.82);
    let w1 = sky_noise2(w_uv);
    let w2 = sky_noise2(w_uv * 2.15 + vec2<f32>(5.2, -3.7));
    let weather = smoothstep(0.37, 0.68, w1 * 0.66 + w2 * 0.34);
    if weather < 0.01 {
        return 0.0;
    }

    // Distinct cumulus dome vertical profile: crisp soft flat bases, towering puffy crowns.
    let top_h = mix(0.48, 1.0, weather);
    let bottom_fade = smoothstep(0.0, 0.14, h_norm);
    let top_fade = 1.0 - smoothstep(top_h * 0.56, top_h, h_norm);
    let height_env = bottom_fade * top_fade;
    if height_env < 0.01 {
        return 0.0;
    }

    let p = wp * 0.018;
    let base_s = textureSampleLevel(cloud_vol, cloud_samp, p, 0.0);
    let detail_s = textureSampleLevel(cloud_vol, cloud_samp, p * 2.75 + vec3<f32>(0.17, -t * 0.005, 0.23), 0.0);

    let billow = base_s.r * 0.65 + base_s.g * 0.35;
    var d = smoothstep(0.28, 0.72, billow * weather * height_env * 2.35);

    // Sculpt fluffy Ghibli/Tiny Glade cauliflower billows along edges.
    let erode = (1.0 - (detail_s.g * 0.62 + detail_s.b * 0.38)) * 0.32;
    d = max(d - erode * (1.0 - d * 0.45), 0.0);
    return d * 1.45;
}

@fragment fn sky_fs(input: SkyOut) -> @location(0) vec4<f32> {
    let a = frame.inverse_view_proj * vec4<f32>(input.ndc, 0.0, 1.0);
    let b = frame.inverse_view_proj * vec4<f32>(input.ndc, 0.5, 1.0);
    let rd = normalize(b.xyz / b.w - a.xyz / a.w);
    let sun_dir = normalize(-frame.sun_direction_illuminance.xyz);
    let sun_cos = dot(rd, sun_dir);
    let up = clamp(rd.y, 0.0, 1.0);
    let tod = glade.env_params.y;

    // Rich storybook clear sky gradient behind the clouds.
    let zenith = frame.zenith_ambient.xyz;
    let horizon = frame.horizon_disc.xyz;
    let ground = frame.ground_exposure.xyz;

    var sky = mix(horizon, zenith, pow(up, 0.42));
    if rd.y < 0.0 {
        sky = mix(horizon, ground * 0.85, clamp(-rd.y * 3.5, 0.0, 1.0));
    }

    // Warm painterly sun halo & disc.
    let sun_glow = pow(max(sun_cos, 0.0), 5.0) * (1.0 - up * 0.55);
    let sun_halo = pow(max(sun_cos, 0.0), 42.0);
    let sun_disc = smoothstep(0.9982, 0.9994, sun_cos);
    let warm_tint = select(vec3<f32>(1.0, 0.78, 0.44), vec3<f32>(0.72, 0.84, 1.0), tod > 2.5);
    sky += warm_tint * sun_glow * 0.38;
    sky += frame.sun_color_count.xyz * sun_halo * 0.50;
    sky += frame.sun_color_count.xyz * sun_disc * 3.4;

    // Crisp twinkling stars in Twilight sky breaks!
    if tod > 2.5 && rd.y > 0.04 {
        let star_uv = floor((rd.xz / max(rd.y + 0.14, 0.14)) * 175.0);
        let h = sky_hash2(star_uv);
        let star = smoothstep(0.993, 0.9994, h) * smoothstep(0.04, 0.30, rd.y);
        let twinkle = 0.72 + 0.28 * sin(glade.time_world.x * 2.5 + h * 40.0);
        sky += vec3<f32>(0.90, 0.95, 1.0) * star * twinkle * 1.4;
    }

    // Volumetric 3D raymarched cumulus clouds aloft (sculpted fluffy domes against clear sky!).
    if rd.y > 0.008 {
        let earth_r = 420.0;
        let cloud_min = 14.0;
        let cloud_max = 38.0;
        let center = vec3<f32>(0.0, -earth_r, 0.0);
        let ro = vec3<f32>(frame.camera_alpha.x, max(frame.camera_alpha.y, 1.0), frame.camera_alpha.z);
        let oc = ro - center;

        let r0 = earth_r + cloud_min;
        let r1 = earth_r + cloud_max;
        let b_dot = dot(oc, rd);
        let c0 = dot(oc, oc) - r0 * r0;
        let c1 = dot(oc, oc) - r1 * r1;
        let disc0 = max(b_dot * b_dot - c0, 0.0);
        let disc1 = max(b_dot * b_dot - c1, 0.0);
        let t_start = max(-b_dot + sqrt(disc0), 0.0);
        let t_end = min(-b_dot + sqrt(disc1), 340.0);

        if t_end > t_start {
            let steps = 40;
            let dt = (t_end - t_start) / f32(steps);
            let jitter = ign(input.clip.xy);
            var t = t_start + dt * jitter;

            let phase = mix(hg_phase(sun_cos, 0.65), hg_phase(sun_cos, -0.25), 0.30);
            // Bright creamy-white sunlit tops & cool lavender-blue shadowed bellies!
            let crown_sun = mix(vec3<f32>(1.0, 0.98, 0.94), frame.sun_color_count.xyz, 0.55) * select(2.35, 0.92, tod > 2.5);
            let belly_amb = mix(zenith * 0.68, horizon * 0.85, 0.35) * select(0.86, 0.45, tod > 2.5);

            var transmittance = 1.0;
            var scattered = vec3<f32>(0.0);

            for (var s = 0; s < steps; s = s + 1) {
                if transmittance < 0.02 {
                    break;
                }
                let pos = ro + rd * t;
                let alt = length(pos - center) - earth_r;
                let h_norm = clamp((alt - cloud_min) / (cloud_max - cloud_min), 0.0, 1.0);
                let density = sample_cloud_density(pos, h_norm);

                if density > 0.005 {
                    var sun_od = 0.0;
                    let l_step = 4.2;
                    for (var ls = 1; ls <= 4; ls = ls + 1) {
                        let lp = pos + sun_dir * (l_step * f32(ls));
                        let l_alt = length(lp - center) - earth_r;
                        let lh = clamp((l_alt - cloud_min) / (cloud_max - cloud_min), 0.0, 1.0);
                        sun_od += sample_cloud_density(lp, lh) * l_step;
                    }
                    let beer = exp(-sun_od * 0.55);
                    let powder = 1.0 - exp(-sun_od * 1.25);
                    let direct_e = max(beer, exp(-sun_od * 0.16) * 0.38) * (0.72 + 0.60 * powder);
                    let height_lift = mix(0.42, 1.25, h_norm);

                    let light_in = crown_sun * direct_e * (0.55 + 1.85 * phase) + belly_amb * height_lift;
                    let sigma = density * 0.34;
                    let step_trans = exp(-sigma * dt);
                    scattered += transmittance * light_in * (1.0 - step_trans);
                    transmittance *= step_trans;
                }
                t += dt;
            }

            let horizon_blend = smoothstep(0.012, 0.09, rd.y);
            let cloud_alpha = (1.0 - transmittance) * horizon_blend;
            let cloud_col = scattered / max(1.0 - transmittance, 0.0001);
            let misted = mix(horizon, cloud_col, smoothstep(0.01, 0.16, rd.y));
            sky = mix(sky, misted, cloud_alpha);
        }
    }

    return vec4<f32>(finite_hdr(sky), 1.0);
}
