use glam::{Mat4, Quat, Vec3, Vec4};
use openxr as xr;

// Off-center OpenXR FOVs in a right-handed, -Z forward space. Vulkan depth is 0..1.
fn projection(f: xr::Fovf) -> Mat4 {
    let (l, r, b, t) = (
        f.angle_left.tan(),
        f.angle_right.tan(),
        f.angle_down.tan(),
        f.angle_up.tan(),
    );
    let (w, h) = (r - l, b - t);
    let (near, far) = (0.15, 48.0);
    let z = far / (near - far);
    Mat4::from_cols(
        Vec4::new(2. / w, 0., 0., 0.),
        Vec4::new(0., 2. / h, 0., 0.),
        Vec4::new((r + l) / w, (b + t) / h, z, -1.),
        Vec4::new(0., 0., z * near, 0.),
    )
}

pub fn constants(
    view: &xr::View,
    movie: &crate::playback::Frame,
    status: u32,
    encode: bool,
) -> [f32; 32] {
    let p = view.pose.position;
    let q = view.pose.orientation;
    let pose = Mat4::from_rotation_translation(
        Quat::from_xyzw(q.x, q.y, q.z, q.w).normalize(),
        Vec3::new(p.x, p.y, p.z),
    );
    let mut data = [0.; 32];
    data[..16].copy_from_slice(&(projection(view.fov) * pose.inverse()).to_cols_array());
    data[16..20].copy_from_slice(&[p.x, p.y, p.z, if encode { 1. } else { 0. }]);
    let l = movie.layout;
    data[20..24].copy_from_slice(&[
        l.width as f32,
        l.height as f32,
        l.stride as f32,
        l.rows as f32,
    ]);
    data[24..28].copy_from_slice(&[
        l.semi as u8 as f32,
        status as f32,
        l.full as u8 as f32,
        l.hd as u8 as f32,
    ]);
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_and_screen_uniforms() {
        let mut view = xr::View {
            pose: xr::Posef::IDENTITY,
            fov: xr::Fovf {
                angle_left: -0.8,
                angle_right: 0.8,
                angle_up: 0.8,
                angle_down: -0.8,
            },
        };
        let movie = crate::playback::Frame {
            layout: crate::playback::Layout {
                width: 1280,
                height: 720,
                stride: 1280,
                rows: 720,
                semi: false,
                full: false,
                hd: true,
            },
            ..Default::default()
        };
        assert!(
            movie.bytes.is_empty() && movie.serial == 0 && movie.pts == 0 && movie.generation == 0
        );
        view.pose.position.x = -0.032;
        let left = constants(&view, &movie, 0, false);
        view.pose.position.x = 0.032;
        let right = constants(&view, &movie, 1, true);
        assert!(left[12] > 0. && right[12] < 0.);
        assert_eq!(left[19], 0.);
        assert_eq!(right[19], 1.);
        assert_eq!(&left[20..28], &[1280., 720., 1280., 720., 0., 0., 0., 1.]);
        assert_eq!(right[25], 1.);
    }
}
