// Turning an object or bone towards the camera, as Blender's Damped Track, Locked Track and
// Track To constraints aimed at one do. Everything is in the app's world space, +Y up, with
// the axes already turned from Blender's by `from_blender`.

use glam::Mat3;
use glam::Quat;
use glam::Vec3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Facing {
    // The shortest turn that points `track` at the camera.
    Damped { track: Vec3 },
    // A turn around `lock` only, as far as brings `track` closest to the camera.
    Locked { track: Vec3, lock: Vec3 },
    // `track` at the camera, `up` as upright as it can be: towards +Y, or with `target_up`,
    // towards the camera's own Z axis.
    TrackTo { track: Vec3, up: Vec3, target_up: bool },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    pub position: Vec3,
    pub rotation: Quat,
}

// Where one of Blender's axes ends up in the app: glTF turns Blender's +Z, up, into +Y, and
// Blender's +Y into -Z.
pub fn from_blender(axis: Vec3) -> Vec3 {
    Vec3::new(axis.x, axis.z, -axis.y)
}

// The world rotation that faces `eye`, from `rotation`, the one the object has without it, at
// `position`. None when there's no way to tell, as with the camera right where the object is,
// which leaves the object as it is.
pub fn face(facing: &Facing, rotation: Quat, position: Vec3, eye: &Eye) -> Option<Quat> {
    let to_eye = (eye.position - position).try_normalize()?;
    match *facing {
        Facing::Damped { track } => {
            Some(Quat::from_rotation_arc(rotation * track, to_eye) * rotation)
        }
        Facing::Locked { track, lock } => {
            let lock = (rotation * lock).try_normalize()?;
            let flat = |v: Vec3| (v - lock * v.dot(lock)).try_normalize();
            let (now, wanted) = (flat(rotation * track)?, flat(to_eye)?);
            let angle = now.cross(wanted).dot(lock).atan2(now.dot(wanted));
            Some(Quat::from_axis_angle(lock, angle) * rotation)
        }
        Facing::TrackTo { track, up, target_up } => {
            let above = if target_up { eye.rotation * Vec3::Z } else { Vec3::Y };
            let upright = |v: Vec3| (v - to_eye * v.dot(to_eye)).try_normalize();
            // Looking straight along `above`, any turn around the track axis would do: the
            // object's own up keeps it from spinning, or its side, when its up is the axis
            // looking along too.
            let side = track.cross(up);
            let up_now = upright(above)
                .or_else(|| upright(rotation * up))
                .or_else(|| upright(rotation * side).map(|s| s.cross(to_eye)))?;
            let from = Mat3::from_cols(track, up, track.cross(up));
            let to = Mat3::from_cols(to_eye, up_now, to_eye.cross(up_now));
            Some(Quat::from_mat3(&(to * from.transpose())).normalize())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Vec3 = Vec3::new(1.0, 0.5, -2.0);

    fn eye(offset: Vec3) -> Eye {
        Eye { position: AT + offset, rotation: Quat::IDENTITY }
    }

    fn near(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-4
    }

    #[test]
    fn blender_axes_land_on_glb_ones() {
        assert_eq!(from_blender(Vec3::Z), Vec3::Y);
        assert_eq!(from_blender(Vec3::Y), Vec3::NEG_Z);
        assert_eq!(from_blender(Vec3::NEG_X), Vec3::NEG_X);
    }

    #[test]
    fn damped_track_points_the_axis_at_the_camera() {
        let facing = Facing::Damped { track: Vec3::Z };
        let start = Quat::from_rotation_y(0.4);
        let aimed = face(&facing, start, AT, &eye(Vec3::new(3.0, 1.0, 0.0))).unwrap();
        assert!(near(aimed * Vec3::Z, Vec3::new(3.0, 1.0, 0.0).normalize()));
    }

    #[test]
    fn locked_track_only_turns_around_its_lock() {
        let facing = Facing::Locked { track: Vec3::Z, lock: Vec3::Y };
        let aimed = face(&facing, Quat::IDENTITY, AT, &eye(Vec3::new(2.0, 5.0, 0.0))).unwrap();
        assert!(near(aimed * Vec3::Y, Vec3::Y));
        assert!(near(aimed * Vec3::Z, Vec3::X));
        let behind = face(&facing, Quat::IDENTITY, AT, &eye(Vec3::new(0.0, 0.0, -4.0))).unwrap();
        assert!(near(behind * Vec3::Z, Vec3::NEG_Z));
    }

    #[test]
    fn track_to_points_the_axis_and_keeps_up_upright() {
        let facing = Facing::TrackTo { track: Vec3::NEG_Z, up: Vec3::Y, target_up: false };
        let start = Quat::from_rotation_z(1.0);
        let aimed = face(&facing, start, AT, &eye(Vec3::new(4.0, 0.0, 0.0))).unwrap();
        assert!(near(aimed * Vec3::NEG_Z, Vec3::X));
        assert!(near(aimed * Vec3::Y, Vec3::Y));
    }

    #[test]
    fn track_to_can_keep_up_with_the_camera() {
        let facing = Facing::TrackTo { track: Vec3::Z, up: Vec3::Y, target_up: true };
        let tilted =
            Eye { position: AT + Vec3::new(0.0, 0.0, 5.0), rotation: Quat::from_rotation_y(0.3) };
        let aimed = face(&facing, Quat::IDENTITY, AT, &tilted).unwrap();
        assert!(near(aimed * Vec3::Z, Vec3::Z));
        let wanted = tilted.rotation * Vec3::Z;
        let wanted = (wanted - Vec3::Z * wanted.dot(Vec3::Z)).normalize();
        assert!(near(aimed * Vec3::Y, wanted));
    }

    #[test]
    fn straight_above_track_to_keeps_its_own_up() {
        let facing = Facing::TrackTo { track: Vec3::NEG_Z, up: Vec3::Y, target_up: false };
        let aimed = face(&facing, Quat::IDENTITY, AT, &eye(Vec3::new(0.0, 3.0, 0.0))).unwrap();
        assert!(near(aimed * Vec3::NEG_Z, Vec3::Y));
        assert!(aimed.is_finite());
    }

    #[test]
    fn a_camera_on_the_object_leaves_it_alone() {
        let facing = Facing::Damped { track: Vec3::Z };
        assert_eq!(face(&facing, Quat::IDENTITY, AT, &eye(Vec3::ZERO)), None);
    }
}
