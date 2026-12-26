//! Export on a separate thread after two minutes at 60 Hz.
use android_activity::AndroidApp;
use std::{io::Write, time::Instant};
pub struct Sample {
    pub interval: f64,
    pub wait: f64,
    pub after: f64,
    pub draw: f64,
    pub gpu: Option<f64>,
    pub serial: u64,
    pub pts: i64,
    pub clock: i64,
    pub paused: bool,
    pub pacing: f64,
    pub recorded: bool,
    pub ahb: bool,
    pub host_video_bytes: usize,
}
const COUNT: usize = 7200;
#[derive(Default)]
pub struct Capture {
    last: Option<Instant>,
    warmup: usize,
    rows: Vec<Sample>,
    done: bool,
}
impl Capture {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn record(&mut self, now: Instant, web: bool, mut row: Sample, app: &AndroidApp) {
        if self.done {
            return;
        }
        let Some(last) = self.last.replace(now) else {
            return;
        };
        if self.warmup < 180 {
            if self.warmup == 0 {
                self.rows.reserve(COUNT);
            }
            self.warmup += 1;
            return;
        }
        row.interval = (now - last).as_secs_f64() * 1000.;
        self.rows.push(row);
        if self.rows.len() == COUNT {
            self.done = true;
            let rows = std::mem::take(&mut self.rows);
            if let Some(dir) = app.internal_data_path() {
                std::thread::spawn(move || {
                    let export = || -> std::io::Result<()> {
                        let name = if web { "web" } else { "cinema" };
                        let tmp = dir.join(format!("{name}.tmp"));
                        let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
                        writeln!(out,"interval,submit_ms,wait_ms,after_wait_ms,draw_ms,prior_gpu_ms,video_serial,video_pts_us,media_clock_us,paused,ahb,host_video_bytes,pace_ms,recorded")?;
                        for (i, r) in rows.iter().enumerate() {
                            writeln!(
                                out,
                                "{},{:.6},{:.6},{:.6},{:.6},{},{},{},{},{},{},{},{:.6},{}",
                                i + 1,
                                r.interval,
                                r.wait,
                                r.after,
                                r.draw,
                                r.gpu.map(|x| format!("{x:.6}")).unwrap_or_default(),
                                r.serial,
                                r.pts,
                                r.clock,
                                r.paused,
                                r.ahb,
                                r.host_video_bytes,
                                r.pacing,
                                r.recorded
                            )?;
                        }
                        out.flush()?;
                        std::fs::rename(tmp, dir.join(format!("{name}.csv")))
                    };
                    match export() {
                        Ok(()) => log::info!("CAPTURE_READY n={COUNT} web={web}"),
                        Err(e) => log::error!("Export: {e}"),
                    }
                });
            }
        }
    }
}
