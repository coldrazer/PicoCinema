use anyhow::{ensure, Result};
use std::time::{Duration, Instant};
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
        use crate::theater::{auditorium, build, Vertex};
        let room = auditorium();
        let v = &room.vertices;
        assert_eq!(std::mem::size_of::<Vertex>(), 40);
        assert!(v.iter().all(|v| v.pos.iter().all(|n| n.is_finite())));
        assert_eq!(v.iter().filter(|v| v.data[2] == 1.).count(), 4);
        // The room pipeline has no discard, so lettering must never reach it.
        let lettering = |&i: &u32| matches!(v[i as usize].data[2] as i32, 3 | 5..=10);
        assert!(!room.indices[..room.solid].iter().any(lettering));
        assert!(room.indices[room.solid..].iter().all(lettering));
        // Sorting and sharing corners must keep every triangle of the room.
        let bits = |v: &Vertex| (v.pos.map(f32::to_bits), v.data.map(f32::to_bits));
        let mut before: Vec<_> = build()
            .chunks(3)
            .map(|t| [0, 1, 2].map(|i| bits(&t[i])))
            .collect();
        let mut after: Vec<_> = room
            .indices
            .chunks(3)
            .map(|t| [0, 1, 2].map(|i| bits(&v[t[i] as usize])))
            .collect();
        before.sort();
        after.sort();
        assert!(before == after);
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

// Limit how often a lost audio stream is reopened. Unplugging headphones needs
// one attempt. A device that keeps failing must not stall the picture.
#[derive(Default)]
pub struct Retry {
    count: u32,
    last: Option<Instant>,
}
impl Retry {
    pub fn after(&mut self, now: Instant) -> Option<Duration> {
        let quiet = Duration::from_secs(10);
        if self.last.replace(now).is_some_and(|t| now - t > quiet) {
            self.count = 0;
        }
        self.count += 1;
        match self.count {
            1 => Some(Duration::ZERO),
            2..=6 => Some(Duration::from_millis(200)),
            _ => None,
        }
    }
}
#[test]
fn lost_audio_is_retried_then_abandoned() {
    let mut r = Retry::default();
    let mut t = Instant::now();
    // Separate unplug events each get an immediate new stream.
    for _ in 0..20 {
        assert_eq!(r.after(t), Some(Duration::ZERO));
        t += Duration::from_secs(11);
    }
    // A burst of failures is spaced out and then given up.
    let mut r = Retry::default();
    let waits: Vec<_> = (0..7).map(|_| r.after(t)).collect();
    assert_eq!(waits[0], Some(Duration::ZERO));
    assert!(waits[1..6]
        .iter()
        .all(|w| *w == Some(Duration::from_millis(200))));
    assert_eq!(waits[6], None);
}

// ITU-T H.264 §7.4.1: nal_ref_idc == 0 identifies non-reference slices.
// Only accept Annex B samples made entirely of ordinary, disposable slices.
// Keep metadata, parameter sets, unknown framing and reference pictures intact.
pub fn discard_preroll(mut data: &[u8], pts: i64, target: i64) -> bool {
    if pts < 0 || pts >= target.saturating_sub(1500) {
        return false;
    }
    loop {
        let Some(body) = data
            .strip_prefix(&[0, 0, 0, 1])
            .or_else(|| data.strip_prefix(&[0, 0, 1]))
        else {
            return false;
        };
        if body.first() != Some(&1) || body.len() < 2 {
            return false;
        }
        match body.windows(3).position(|w| w == [0, 0, 1]) {
            None => return true,
            Some(n) if n >= 2 => data = &body[n..],
            _ => return false,
        }
    }
}
#[test]
fn preroll_keeps_dependencies_and_target() {
    let sample = [0, 0, 0, 1, 1, 128, 0, 0, 1, 1, 128];
    assert!(discard_preroll(&sample, 1000, 10000));
    assert!(!discard_preroll(&sample, 9500, 10000));
    for head in [0x41, 0x65, 0x67, 0x06, 0x81] {
        let mut mixed = sample;
        mixed[9] = head;
        assert!(!discard_preroll(&mixed, 1000, 10000));
    }
    assert!(!discard_preroll(&[1, 2, 3], 1000, 10000));
    assert!(!discard_preroll(&[0, 0, 1, 1], 1000, 10000));
}
