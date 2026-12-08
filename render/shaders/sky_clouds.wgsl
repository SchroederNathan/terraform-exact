// Stylized storybook sky dome + true 3D volumetric raymarched clouds with
// Beer-Lambert extinction, Henyey-Greenstein silver lining, powder multi-scattering,
// and Time-of-Day atmosphere harmonization.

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

fn sample_cloud_density(pos: vec3<f32>, h_norm: f32) -> f32 {
    let t = glade.time_world.x;
    let drift = vec3<f32>(t * 0.42, 0.0, t * 0.21);
    let p = (pos + drift) * 0.0085;
    let base_sample = textureSampleLevel(cloud_vol, cloud_samp, p, 0.0);
    let detail_sample = textureSampleLevel(cloud_vol, cloud_samp, p * 2.65 + vec3<f32>(0.21, -t * 0.004, 0.14), 0.0);

    // Cumulus vertical profile: flat soft bottoms, puffy billowing rounded tops.
    let bottom_fade = smoothstep(0.0, 0.22, h_norm);
    let top_fade = 1.0 - smoothstep(0.55, 1.0, h_norm);
    let height_env = bottom_fade * top_fade;

    let base_shape = base_sample.r * 0.72 + base_sample.g * 0.28;
    let coverage = glade.env_params.z;
    var d = smoothstep(1.0 - coverage * 0.92, 0.95, base_shape * height_env * 1.48);

    // Carve delicate wispy billowing edges using 3D Worley erosion.
    let erode = (1.0 - (detail_sample.g * 0.65 + detail_sample.b * 0.35)) * 0.34;
    d = max(d - erode * (1.0 - d * 0.55), 0.0);
    return d;
}

@fragment fn sky_fs(input: SkyOut) -> @location(0) vec4<f32> {
    let a = frame.inverse_view_proj * vec4<f32>(input.ndc, 0.0, 1.0);
    let b = frame.inverse_view_proj * vec4<f32>(input.ndc, 0.5, 1.0);
    let rd = normalize(b.xyz / b.w - a.xyz / a.w);
    let sun_dir = normalize(-frame.sun_direction_illuminance.xyz);
    let sun_cos = dot(rd, sun_dir);
    let up = clamp(rd.y, 0.0, 1.0);
    let tod = glade.env_params.y;

    // Rich storybook sky gradient matching the engine's Environment lighting.
    let zenith = frame.zenith_ambient.xyz;
    let horizon = frame.horizon_disc.xyz;
    let ground = frame.ground_exposure.xyz;

    var sky = mix(horizon, zenith, pow(up, 0.58));
    if rd.y < 0.0 {
        sky = mix(horizon, ground * 0.85, clamp(-rd.y * 3.5, 0.0, 1.0));
    }

    // Warm painterly horizon glow band toward the sun.
    let sun_glow = pow(max(sun_cos, 0.0), 6.0) * (1.0 - up * 0.65);
    let sun_halo = pow(max(sun_cos, 0.0), 48.0);
    let sun_disc = smoothstep(0.9982, 0.9994, sun_cos);
    let warm_tint = select(vec3<f32>(1.0, 0.78, 0.45), vec3<f32>(0.75, 0.84, 1.0), tod > 2.5);
    sky += warm_tint * sun_glow * 0.42;
    sky += frame.sun_color_count.xyz * sun_halo * 0.55;
    sky += frame.sun_color_count.xyz * sun_disc * 3.2;

    // Subtle twinkling stars in Twilight mode.
    if tod > 2.5 && rd.y > 0.06 {
        let star_uv = floor((rd.xz / max(rd.y + 0.15, 0.15)) * 165.0);
        let h = fract(sin(dot(star_uv, vec2<f32>(12.9898, 78.233))) * 43758.5453);
        let star = smoothstep(0.994, 0.9995, h) * smoothstep(0.06, 0.35, rd.y);
        let twinkle = 0.7 + 0.3 * sin(glade.time_world.x * 2.5 + h * 40.0);
        sky += vec3<f32>(0.85, 0.92, 1.0) * star * twinkle * 1.1;
    }

    // Volumetric 3D raymarched clouds aloft (curved planetary shell for lush horizon wrap).
    if rd.y > 0.015 {
        let earth_r = 920.0;
        let cloud_min = 34.0;
        let cloud_max = 66.0;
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
        let t_end = min(-b_dot + sqrt(disc1), 540.0);

        if t_end > t_start {
            let steps = 32;
            let dt = (t_end - t_start) / f32(steps);
            let jitter = ign(input.clip.xy);
            var t = t_start + dt * jitter;

            let phase = mix(hg_phase(sun_cos, 0.62), hg_phase(sun_cos, -0.22), 0.32);
            let lit_sun = frame.sun_color_count.xyz * select(1.45, 0.75, tod > 2.5);
            let shadow_ambient = mix(zenith * 0.85, horizon * 0.95, 0.42) * select(0.78, 0.45, tod > 2.5);

            var transmittance = 1.0;
            var scattered = vec3<f32>(0.0);

            for (var s = 0; s < steps; s = s + 1) {
                if transmittance < 0.025 {
                    break;
                }
                let pos = ro + rd * t;
                let alt = length(pos - center) - earth_r;
                let h_norm = clamp((alt - cloud_min) / (cloud_max - cloud_min), 0.0, 1.0);
                let density = sample_cloud_density(pos, h_norm);

                if density > 0.004 {
                    // 4-step sun light march through the volume for genuine self-shadowing!
                    var sun_od = 0.0;
                    let l_step = 4.6;
                    for (var ls = 1; ls <= 4; ls = ls + 1) {
                        let lp = pos + sun_dir * (l_step * f32(ls));
                        let l_alt = length(lp - center) - earth_r;
                        let lh = clamp((l_alt - cloud_min) / (cloud_max - cloud_min), 0.0, 1.0);
                        sun_od += sample_cloud_density(lp, lh) * l_step;
                    }
                    // Multi-scattering Beer + Powder approximation for creamy Ghibli/Tiny Glade clouds.
                    let beer = exp(-sun_od * 0.42);
                    let powder = 1.0 - exp(-sun_od * 0.95);
                    let direct_e = max(beer, exp(-sun_od * 0.14) * 0.32) * (0.65 + 0.55 * powder);
                    let amb_e = mix(0.45, 1.12, h_norm);

                    let light_in = lit_sun * direct_e * (0.42 + 1.85 * phase) + shadow_ambient * amb_e;
                    let sigma = density * 0.145;
                    let step_trans = exp(-sigma * dt);
                    scattered += transmittance * light_in * (1.0 - step_trans);
                    transmittance *= step_trans;
                }
                t += dt;
            }

            // Aerial perspective: distant horizon clouds softly melt into the warm mist.
            let horizon_blend = smoothstep(0.018, 0.14, rd.y);
            let cloud_alpha = (1.0 - transmittance) * horizon_blend;
            let cloud_col = scattered / max(1.0 - transmittance, 0.0001);
            let misted = mix(horizon, cloud_col, smoothstep(0.015, 0.22, rd.y));
            sky = mix(sky, misted, cloud_alpha);
        }
    }

    return vec4<f32>(finite_hdr(sky), 1.0);
}
