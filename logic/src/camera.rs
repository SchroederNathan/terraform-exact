use exact_game::*;

use crate::types::{GladeState, OrbitCamera, WORLD_HALF};

const ORBIT_SENS: f32 = 0.0055;
const PAN_SPEED: f32 = 14.0;
const KEY_ORBIT_SPEED: f32 = 1.65;
const MIN_PITCH: f32 = 0.22;
const MAX_PITCH: f32 = 1.28;
const MIN_DIST: f32 = 7.5;
const MAX_DIST: f32 = 46.0;

pub fn screen_ray(w: &World, viewport: Vec2, pos: Vec2) -> Option<(Vec3, Vec3)> {
    if viewport.x <= 1.0 || viewport.y <= 1.0 {
        return None;
    }
    let cam_e = w.named("camera")?;
    let cam = *w.get::<Camera>(cam_e)?;
    let pose = w.global(cam_e)?;
    let ndc = Vec3::new(
        pos.x / viewport.x * 2.0 - 1.0,
        1.0 - pos.y / viewport.y * 2.0,
        0.0,
    );
    let inv_proj = cam.matrix(viewport).inverse();
    let near = inv_proj.project_point3(ndc);
    let far = inv_proj.project_point3(ndc.with_z(1.0));
    let origin = pose.transform_point3(Vec3::ZERO);
    let dir = pose.transform_vector3(far - near).normalize();
    Some((origin, dir))
}

pub fn update_camera(w: &mut World, input: &Input) {
    let dt = w.dt();
    let move_stick = input.stick_xz("move");
    let orbit_left = input.held("orbit_left");
    let orbit_right = input.held("orbit_right");
    let zoom_in = input.held("zoom_in");
    let zoom_out = input.held("zoom_out");
    let right_held = input.held("orbit") || input.held("orbit_alt");
    let wheel = input.wheel();
    let pointer_delta = input.pointer().map_or(Vec2::ZERO, |p| p.delta);
    let contacts: Vec<PointerContact> = input.pointers().iter().filter(|p| p.down).copied().collect();

    let (target_x, target_z, yaw, pitch, distance) = {
        let mut cam = w.resource_mut::<OrbitCamera>();

        // Keyboard yaw orbit (Q / E).
        if orbit_left {
            cam.yaw -= KEY_ORBIT_SPEED * dt;
        }
        if orbit_right {
            cam.yaw += KEY_ORBIT_SPEED * dt;
        }
        if zoom_in {
            cam.distance = (cam.distance - 14.0 * dt).clamp(MIN_DIST, MAX_DIST);
        }
        if zoom_out {
            cam.distance = (cam.distance + 14.0 * dt).clamp(MIN_DIST, MAX_DIST);
        }

        // Mouse right-drag / middle-drag orbit.
        if right_held {
            cam.yaw -= pointer_delta.x * ORBIT_SENS;
            cam.pitch = (cam.pitch + pointer_delta.y * ORBIT_SENS).clamp(MIN_PITCH, MAX_PITCH);
            cam.dragging_orbit = true;
        } else {
            cam.dragging_orbit = false;
        }

        // Two-finger touch orbit + pinch zoom.
        if contacts.len() >= 2 {
            let p0 = contacts[0].position;
            let p1 = contacts[1].position;
            let center = [(p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5];
            let dist = math::hypot(p1.x - p0.x, p1.y - p0.y).max(1.0);
            if cam.two_finger_active {
                let dx = center[0] - cam.last_two_center[0];
                let dy = center[1] - cam.last_two_center[1];
                cam.yaw -= dx * ORBIT_SENS * 1.1;
                cam.pitch = (cam.pitch + dy * ORBIT_SENS * 1.1).clamp(MIN_PITCH, MAX_PITCH);
                let ratio = cam.last_pinch_dist / dist;
                cam.distance = (cam.distance * ratio).clamp(MIN_DIST, MAX_DIST);
            }
            cam.last_pinch_dist = dist;
            cam.last_two_center = center;
            cam.two_finger_active = true;
        } else {
            cam.two_finger_active = false;
        }

        // Scroll wheel zoom.
        if wheel.y.abs() > 1e-4 {
            let factor = 1.0 + (wheel.y * 0.0014).clamp(-0.25, 0.25);
            cam.distance = (cam.distance * factor).clamp(MIN_DIST, MAX_DIST);
        }

        // WASD / Arrow camera panning aligned with camera yaw.
        if move_stick.length_squared() > 1e-4 {
            let turn = Quat::from_rotation_y(cam.yaw);
            let step = turn * move_stick * PAN_SPEED * (cam.distance / 22.0).clamp(0.5, 1.8) * dt;
            let limit = WORLD_HALF - 4.0;
            cam.target_x = (cam.target_x + step.x).clamp(-limit, limit);
            cam.target_z = (cam.target_z + step.z).clamp(-limit, limit);
        }

        (cam.target_x, cam.target_z, cam.yaw, cam.pitch, cam.distance)
    };

    let ground_y = w.resource::<GladeState>().terrain.height_at(target_x, target_z).max(0.0);
    let target_y = {
        let mut cam = w.resource_mut::<OrbitCamera>();
        cam.target_y = math::ease(cam.target_y, ground_y + 0.65, 0.12, dt);
        cam.target_y
    };

    apply_camera_transform(w, Vec3::new(target_x, target_y, target_z), yaw, pitch, distance);
}

pub fn apply_camera_transform(w: &mut World, target: Vec3, yaw: f32, pitch: f32, distance: f32) {
    let (sy, cy) = math::sin_cos(yaw);
    let (sp, cp) = math::sin_cos(pitch);
    let offset = Vec3::new(sy * cp * distance, sp * distance, cy * cp * distance);
    let eye = target + offset;
    *w.require_mut::<Transform>("camera") =
        Transform::at(eye.x, eye.y, eye.z).looking_at(target, Vec3::Y);
}
