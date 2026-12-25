use anyhow::{ensure, Result};
pub const MAX_BYTES: usize = 4096 * 2304 * 3 / 2;
#[derive(Default, Debug, Clone, Copy)]
pub struct Layout {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub rows: usize,
    pub semi: bool,
    pub full: bool,
    pub hd: bool,
}
impl Layout {
    pub fn size(self) -> Result<usize> {
        ensure!(
            (2..=3840).contains(&self.width)
                && (2..=2160).contains(&self.height)
                && self.stride >= self.width
                && self.rows >= self.height
                && self.stride <= 4096
                && self.rows <= 2304
                && (self.stride | self.rows | self.width | self.height) & 1 == 0,
            "unsupported YUV geometry: {self:?}"
        );
        let size = self.stride * self.rows * 3 / 2;
        ensure!(size <= MAX_BYTES, "exceeds screen allocation");
        Ok(size)
    }
}
#[derive(Default)]
pub struct Frame {
    #[cfg(target_os = "android")]
    pub picture: Option<std::sync::Arc<crate::surface::Picture>>,
    pub bytes: Vec<u8>,
    pub serial: u64,
    pub generation: u64,
    pub pts: i64,
    pub layout: Layout,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn padded_video() {
        let mut l = Layout {
            width: 1920,
            height: 1080,
            stride: 1920,
            rows: 1088,
            ..Default::default()
        };
        assert_eq!(l.size().unwrap(), 3133440);
        l.rows = 1080;
        l.stride = 1918;
        assert!(l.size().is_err());
        l.stride = 1920;
        l.height = 1079;
        assert!(l.size().is_err());
        l.width = 3840;
        l.stride = 3840;
        assert!(l.size().is_err());
    }
    #[test]
    fn uhd_layout() {
        let mut l = Layout {
            width: 3840,
            height: 2160,
            stride: 4096,
            rows: 2176,
            ..Default::default()
        };
        assert_eq!(l.size().unwrap(), 4096 * 2176 * 3 / 2);
        l.width = 4096;
        assert!(l.size().is_err());
    }
    #[test]
    fn room_is_valid() {
        let v = crate::theater::auditorium();
        assert_eq!(std::mem::size_of::<crate::theater::Vertex>(), 40);
        assert_eq!(v.len() % 3, 0);
        assert!(v.iter().all(|v| v.pos.iter().all(|n| n.is_finite())));
        assert_eq!(v.iter().filter(|v| v.data[2] == 1.).count(), 6);
    }
}

// Scale signed PCM with a wider intermediate. Never change Android system volume.
pub fn gain(bytes: &[u8], percent: u8, out: &mut Vec<i16>) {
    out.clear();
    out.extend(bytes.as_chunks::<2>().0.iter().map(|s| {
        let v = i16::from_le_bytes([s[0], s[1]]);
        (v as i32 * percent.min(100) as i32 / 100) as i16
    }));
}
#[cfg(test)]
#[test]
fn volume_is_bounded() {
    let mut out = Vec::new();
    for (v, want) in [(0, [0, 0]), (50, [-16384, 16383]), (100, [-32768, 32767])] {
        gain(&[0, 128, 255, 127], v, &mut out);
        assert_eq!(out, want)
    }
}
