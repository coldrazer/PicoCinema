//! The media thread owns the codecs. Ref-counted surface frames or owned YUV bytes
//! cross into the renderer. No codec buffer pointer outlives releaseOutputBuffer.
use crate::{
    library::{Captions, Movie},
    playback::{Frame, Layout},
};
use android_activity::AndroidApp;
use anyhow::{bail, ensure, Context, Result};
use log::{error, info};
use ndk_sys::*;
use std::{
    ffi::CStr,
    os::fd::{AsRawFd, OwnedFd},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicU8, Ordering::Relaxed},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

// Wakes end a wait at once. This only bounds the damage if one is ever missed.
const IDLE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy)]
struct Request {
    index: usize,
    target: i64,
    generation: u64,
}
#[derive(Default)]
pub struct State {
    playing: AtomicBool,
    pub stop: AtomicBool,
    pub failed: AtomicBool,
    pub clock: AtomicI64,
    pub duration: AtomicI64,
    pub volume: AtomicU8,
    pub hardware: AtomicBool,
    // The movie has a sound track that can't be played.
    pub silent: AtomicBool,
    pub captions: Mutex<Arc<Captions>>,
    generation: AtomicU64,
    pending: Mutex<Option<Request>>,
    next: Mutex<Frame>,
}
pub struct Player(pub Arc<State>, Option<thread::JoinHandle<()>>);
impl Player {
    pub fn start(app: AndroidApp, movies: Arc<[Movie]>, initial: usize, hardware: bool) -> Self {
        let state = Arc::new(State {
            volume: AtomicU8::new(100),
            hardware: AtomicBool::new(hardware),
            ..Default::default()
        });
        let shared = state.clone();
        let handle = thread::spawn(move || {
            let mut request = Request {
                index: initial,
                target: 0,
                generation: 0,
            };
            let mut serial = 0;
            let mut loaded = None;
            loop {
                let movie = &movies[request.index];
                if loaded != Some(request.index) {
                    let captions = Captions::load(movie);
                    *shared.captions.lock().unwrap() = Arc::new(captions);
                    loaded = Some(request.index);
                }
                info!(
                    "LOAD index={} target={} cues={}",
                    request.index,
                    request.target,
                    shared.captions.lock().unwrap().len()
                );
                shared.failed.store(false, Relaxed);
                if let Err(e) = play(&app, &shared, movie, request, &mut serial) {
                    if shared.hardware.swap(false, Relaxed) {
                        log::warn!("Surface playback failed: {e:#}. Retrying with YUV buffers");
                        request.target = shared.clock.load(Relaxed);
                        continue;
                    }
                    error!("Playback error: {e:#}");
                    shared.failed.store(true, Relaxed);
                }
                loop {
                    if shared.stop.load(Relaxed) {
                        return;
                    }
                    if let Some(r) = shared.pending.lock().unwrap().take() {
                        // One movie's trouble must not slow the next one down.
                        if r.index != request.index {
                            shared.hardware.store(hardware, Relaxed);
                        }
                        request = r;
                        break;
                    }
                    thread::park_timeout(IDLE);
                }
            }
        });
        Self(state, Some(handle))
    }
    // The media thread parks while it has nothing to do. Every change that it
    // must notice wakes it. An early wake is kept, so none can be missed.
    fn wake(&self) {
        if let Some(h) = &self.1 {
            h.thread().unpark();
        }
    }
    pub fn play(&self, playing: bool) {
        if self.0.playing.swap(playing, Relaxed) != playing {
            self.wake();
        }
    }
    // Replace pending seeks so a burst of input cannot build up a decode queue.
    pub fn load(&self, index: usize, target: i64) -> u64 {
        let mut pending = self.0.pending.lock().unwrap();
        let generation = self.0.generation.fetch_add(1, Relaxed) + 1;
        *pending = Some(Request {
            index,
            target,
            generation,
        });
        self.0.clock.store(target, Relaxed);
        drop(pending);
        self.wake();
        generation
    }
    pub fn receive(&self, current: &mut Frame) {
        if let Ok(mut next) = self.0.next.try_lock() {
            if next.serial > current.serial && next.generation == self.0.generation.load(Relaxed) {
                std::mem::swap(current, &mut next);
            }
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.0.stop.store(true, Relaxed);
        self.wake();
        if let Some(h) = self.1.take() {
            let _ = h.join();
        }
    }
}
struct Source {
    fd: OwnedFd,
    offset: i64,
    length: i64,
}
fn source(app: &AndroidApp, movie: &Movie) -> Result<Source> {
    if let Some(path) = &movie.file {
        info!("Source local MP4");
        let file = std::fs::File::open(path)?;
        return Ok(Source {
            length: file.metadata()?.len() as i64,
            offset: 0,
            fd: file.into(),
        });
    }
    let asset = app
        .asset_manager()
        .open(c"orbit.mp4")
        .context("missing demo")?
        .open_file_descriptor()?;
    info!("Source bundled orbit.mp4");
    Ok(Source {
        fd: asset.fd,
        offset: asset.offset as i64,
        length: asset.size as i64,
    })
}
fn check(code: media_status_t) -> Result<()> {
    ensure!(code.0 == 0, "Media NDK error {}", code.0);
    Ok(())
}
struct Format(*mut AMediaFormat);
impl Drop for Format {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                AMediaFormat_delete(self.0);
            }
        }
    }
}
impl Format {
    fn int(&self, key: &CStr, default: i32) -> i32 {
        let mut n = 0;
        if unsafe { AMediaFormat_getInt32(self.0, key.as_ptr(), &mut n) } {
            n
        } else {
            default
        }
    }
    fn layout(&self) -> Result<Layout> {
        let w = self.int(c"width", 0);
        let h = self.int(c"height", 0);
        let format = self.int(c"color-format", 0);
        ensure!(
            matches!(format, 19 | 21),
            "unsupported decoder color format {format}"
        );
        ensure!(
            self.int(c"crop-left", 0) == 0 && self.int(c"crop-top", 0) == 0,
            "nonzero video crop origin"
        );
        let l = Layout {
            width: w as usize,
            height: h as usize,
            stride: self.int(c"stride", w).max(w) as usize,
            rows: self.int(c"slice-height", h).max(h) as usize,
            semi: format == 21,
            full: self.int(c"color-range", 2) == 1,
            hd: match self.int(c"color-standard", 0) {
                1 => true,
                2 | 4 => false,
                _ => h >= 720,
            },
        };
        l.size()?;
        Ok(l)
    }
}
struct Decoder {
    ex: *mut AMediaExtractor,
    codec: *mut AMediaCodec,
    started: bool,
    eos_in: bool,
    avc: bool,
    skipped: usize,
    eos: bool,
    output: Option<(usize, AMediaCodecBufferInfo)>,
    format: Format,
    reader: Option<Arc<crate::surface::Reader>>,
    size: (usize, usize),
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe {
            if !self.codec.is_null() {
                if self.started {
                    AMediaCodec_stop(self.codec);
                }
                AMediaCodec_delete(self.codec);
            }
            if !self.ex.is_null() {
                AMediaExtractor_delete(self.ex);
            }
        }
    }
}
impl Decoder {
    fn open(src: &Source, video: bool, target: i64, surface: bool) -> Result<Option<Self>> {
        unsafe {
            let ex = AMediaExtractor_new();
            ensure!(!ex.is_null(), "extractor");
            let mut d = Self {
                ex,
                codec: null_mut(),
                started: false,
                eos_in: false,
                avc: false,
                skipped: 0,
                eos: false,
                output: None,
                format: Format(null_mut()),
                reader: None,
                size: (0, 0),
            };
            check(AMediaExtractor_setDataSourceFd(
                ex,
                src.fd.as_raw_fd(),
                src.offset,
                src.length,
            ))
            .context("open MP4")?;
            for idx in 0..AMediaExtractor_getTrackCount(ex) {
                let f = Format(AMediaExtractor_getTrackFormat(ex, idx));
                let mut mime = null();
                if f.0.is_null()
                    || !AMediaFormat_getString(f.0, c"mime".as_ptr(), &mut mime)
                    || mime.is_null()
                {
                    continue;
                }
                let kind = CStr::from_ptr(mime).to_string_lossy().into_owned();
                if !kind.starts_with(if video { "video/" } else { "audio/" }) {
                    continue;
                }
                check(AMediaExtractor_selectTrack(ex, idx))?;
                if target > 0 {
                    check(AMediaExtractor_seekTo(
                        ex,
                        target,
                        SeekMode::AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC,
                    ))?;
                }
                d.codec = AMediaCodec_createDecoderByType(mime);
                ensure!(!d.codec.is_null(), "no decoder for {kind}");
                let mut name = null_mut();
                if AMediaCodec_getName(d.codec, &mut name).0 == 0 && !name.is_null() {
                    info!("Decoder {kind} {}", CStr::from_ptr(name).to_string_lossy());
                    AMediaCodec_releaseName(d.codec, name);
                }
                if video {
                    d.avc = kind == "video/avc";
                    let w = f.int(c"width", 0);
                    let h = f.int(c"height", 0);
                    ensure!(
                        (2..=3840).contains(&w)
                            && (2..=2160).contains(&h)
                            && w % 2 == 0
                            && h % 2 == 0,
                        "SDR up to 3840x2160 required"
                    );
                    ensure!(f.int(c"rotation-degrees", 0) == 0, "rotated movie");
                    d.size = (w as usize, h as usize);
                    if surface {
                        d.reader = Some(crate::surface::Reader::new(w, h)?);
                        AMediaFormat_setInt32(f.0, c"allow-frame-drop".as_ptr(), 0);
                    } else {
                        AMediaFormat_setInt32(f.0, c"color-format".as_ptr(), 19);
                    }
                    info!("VIDEO {w}x{h} surface={surface}");
                } else {
                    // Mix surround sound down to stereo. The first key is for
                    // AAC on older Android versions.
                    for key in [c"aac-max-output-channel_count", c"max-output-channel-count"] {
                        AMediaFormat_setInt32(f.0, key.as_ptr(), 2);
                    }
                }
                check(AMediaCodec_configure(
                    d.codec,
                    f.0,
                    d.reader.as_ref().map_or(null_mut(), |r| r.window),
                    null_mut(),
                    0,
                ))
                .context("configure codec")?;
                check(AMediaCodec_start(d.codec))?;
                d.started = true;
                d.format = f;
                return Ok(Some(d));
            }
            Ok(None)
        }
    }
    fn reset(&mut self, target: i64) -> Result<()> {
        unsafe {
            check(AMediaExtractor_seekTo(
                self.ex,
                target,
                SeekMode::AMEDIAEXTRACTOR_SEEK_PREVIOUS_SYNC,
            ))?;
            check(AMediaCodec_flush(self.codec))?;
        }
        self.skipped = 0;
        self.eos = false;
        self.eos_in = false;
        self.output = None;
        Ok(())
    }
    // Keep at most one dequeued output, allowing the codec to apply backpressure.
    fn pump(&mut self, preroll: Option<i64>) -> Result<bool> {
        unsafe {
            if self.eos {
                return Ok(false);
            }
            if self.output.is_some() {
                return Ok(true);
            }
            for _ in 0..4 {
                if self.eos_in {
                    break;
                }
                let idx = AMediaCodec_dequeueInputBuffer(self.codec, 0);
                if idx == -1 {
                    break;
                }
                ensure!(idx >= 0, "input dequeue {idx}");
                let mut cap = 0;
                let dst = AMediaCodec_getInputBuffer(self.codec, idx as usize, &mut cap);
                ensure!(!dst.is_null(), "input buffer missing");
                // Refill the same input buffer while skipping disposable
                // pictures. Keep the target even if decode order differs from PTS.
                let (pts, n) = loop {
                    let pts = AMediaExtractor_getSampleTime(self.ex);
                    let n = AMediaExtractor_readSampleData(self.ex, dst, cap);
                    ensure!(n <= cap as isize, "access unit too large");
                    if n <= 0
                        || !self.avc
                        || !preroll.is_some_and(|t| {
                            t > 0
                                && crate::playback::discard_preroll(
                                    std::slice::from_raw_parts(dst, n as usize),
                                    pts,
                                    t,
                                )
                        })
                    {
                        break (pts, n);
                    }
                    self.skipped += 1;
                    AMediaExtractor_advance(self.ex);
                };
                self.eos_in = n < 0;
                check(AMediaCodec_queueInputBuffer(
                    self.codec,
                    idx as usize,
                    0,
                    n.max(0) as usize,
                    pts.max(0) as u64,
                    if self.eos_in { 4 } else { 0 },
                ))?;
                if !self.eos_in {
                    AMediaExtractor_advance(self.ex);
                }
            }
            let mut info = AMediaCodecBufferInfo {
                offset: 0,
                size: 0,
                presentationTimeUs: 0,
                flags: 0,
            };
            let i = AMediaCodec_dequeueOutputBuffer(
                self.codec,
                &mut info,
                if preroll.is_some() { 300 } else { 0 },
            );
            match i {
                -1 | -3 => return Ok(false),
                -2 => {
                    self.format = Format(AMediaCodec_getOutputFormat(self.codec));
                    ensure!(!self.format.0.is_null(), "output format missing");
                    info!(
                        "Output {}",
                        CStr::from_ptr(AMediaFormat_toString(self.format.0)).to_string_lossy()
                    );
                    return Ok(false);
                }
                n if n < 0 => bail!("output dequeue {n}"),
                _ => {}
            }
            self.output = Some((i as usize, info));
            if info.size == 0 || info.flags & 2 != 0 {
                self.release()?;
                return Ok(false);
            }
            Ok(true)
        }
    }
    fn bytes(&self) -> Result<&[u8]> {
        let (i, b) = self.output.context("no output")?;
        let mut cap = 0;
        unsafe {
            let ptr = AMediaCodec_getOutputBuffer(self.codec, i, &mut cap);
            ensure!(
                !ptr.is_null()
                    && b.offset >= 0
                    && b.size > 0
                    && (b.offset as usize + b.size as usize) <= cap,
                "bad output offset={} size={} capacity={cap}",
                b.offset,
                b.size
            );
            Ok(std::slice::from_raw_parts(
                ptr.add(b.offset as usize),
                b.size as usize,
            ))
        }
    }
    fn pts(&self) -> i64 {
        self.output.unwrap().1.presentationTimeUs
    }
    fn release(&mut self) -> Result<()> {
        let (i, b) = self.output.take().context("no output")?;
        self.eos = b.flags & 4 != 0;
        unsafe { check(AMediaCodec_releaseOutputBuffer(self.codec, i, false)) }
    }
}
// Android closes a stream for good when headphones are unplugged or the main
// audio device changes. Only a new stream can continue, so keep this apart from
// errors in the movie itself.
#[derive(Debug)]
struct StreamLost(&'static str, aaudio_result_t);
impl std::fmt::Display for StreamLost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AAudio {} {}", self.0, self.1)
    }
}
impl std::error::Error for StreamLost {}

struct Sound {
    stream: *mut AAudioStream,
    rate: i64,
    channels: usize,
    partial: usize,
    written: i64,
    first_pts: i64,
    started: bool,
    draining: bool,
    buffered: i64,
    scaled: Vec<i16>,
}
impl Drop for Sound {
    fn drop(&mut self) {
        unsafe {
            if !self.draining {
                AAudioStream_requestStop(self.stream);
            }
            AAudioStream_close(self.stream);
        }
    }
}
impl Sound {
    fn open(d: &Decoder) -> Result<Self> {
        unsafe {
            let rate = d.format.int(c"sample-rate", 0);
            let channels = d.format.int(c"channel-count", 0);
            ensure!(
                rate > 0 && (1..=2).contains(&channels) && d.format.int(c"pcm-encoding", 2) == 2,
                "PCM16 mono/stereo required"
            );
            let mut b = null_mut();
            let mut stream = null_mut();
            ensure!(AAudio_createStreamBuilder(&mut b) == 0, "audio builder");
            AAudioStreamBuilder_setSampleRate(b, rate);
            AAudioStreamBuilder_setChannelCount(b, channels);
            AAudioStreamBuilder_setFormat(b, AAUDIO_FORMAT_PCM_I16);
            let status = AAudioStreamBuilder_openStream(b, &mut stream);
            AAudioStreamBuilder_delete(b);
            if status != 0 || stream.is_null() {
                return Err(StreamLost("open", status).into());
            }
            let frames = AAudioStream_getBufferSizeInFrames(stream);
            info!(
                "AAudio rate={rate} channels={channels} buffer={frames} first_pts={}",
                d.pts()
            );
            Ok(Self {
                stream,
                rate: rate as i64,
                channels: channels as usize,
                partial: 0,
                written: 0,
                first_pts: d.pts(),
                draining: false,
                buffered: i64::from(frames.max(0)) * 1_000_000 / i64::from(rate),
                scaled: Vec::new(),
                started: false,
            })
        }
    }
    fn write(&mut self, d: &mut Decoder, volume: u8) -> Result<()> {
        let data = d.bytes()?;
        let stride = self.channels * 2;
        ensure!(
            data.len() % stride == 0 && self.partial < data.len(),
            "bad PCM"
        );
        let left = &data[self.partial..];
        let pcm = if volume == 100 {
            left.as_ptr().cast()
        } else {
            crate::playback::gain(left, volume, &mut self.scaled);
            self.scaled.as_ptr().cast()
        };
        let n = unsafe { AAudioStream_write(self.stream, pcm, (left.len() / stride) as i32, 0) };
        if n < 0 {
            return Err(StreamLost("write", n).into());
        }
        self.written += n as i64;
        self.partial += n as usize * stride;
        if self.partial == data.len() {
            self.partial = 0;
            d.release()?;
        }
        if !self.started && self.written > 0 {
            let status = unsafe { AAudioStream_requestStart(self.stream) };
            if status != 0 {
                return Err(StreamLost("start", status).into());
            }
            self.started = true;
        }
        Ok(())
    }
    // Project the last device presentation timestamp onto CLOCK_MONOTONIC.
    // AAudio may lack a valid timestamp while starting or resuming.
    fn clock(&self) -> i64 {
        let mut position = 0;
        let mut ns = 0;
        let mut wall = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        unsafe {
            if AAudioStream_getTimestamp(self.stream, libc::CLOCK_MONOTONIC, &mut position, &mut ns)
                == 0
                && libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut wall) == 0
                && (wall.tv_sec * 1_000_000_000 + wall.tv_nsec - ns).abs() < 250_000_000
            {
                position +=
                    (wall.tv_sec * 1_000_000_000 + wall.tv_nsec - ns) * self.rate / 1_000_000_000;
            } else {
                position = AAudioStream_getFramesRead(self.stream);
            }
        }
        self.first_pts + position.clamp(0, self.written) * 1_000_000 / self.rate
    }
}
// Decode and queue a little sound. A new stream starts exactly at the target.
fn feed(a: &mut Decoder, sound: &mut Option<Sound>, target: i64, volume: u8) -> Result<()> {
    for _ in 0..4 {
        if !a.pump(None)? {
            break;
        }
        if sound.is_none() {
            let mut skip = 0;
            if target > 0 && a.pts() < target {
                let rate = i64::from(a.format.int(c"sample-rate", 0));
                let stride = i64::from(a.format.int(c"channel-count", 0)) * 2;
                ensure!(
                    (1..=384000).contains(&rate) && matches!(stride, 2 | 4),
                    "bad audio format"
                );
                let frames = (target.saturating_sub(a.pts()).saturating_mul(rate)) / 1_000_000;
                skip = frames.saturating_mul(stride) as usize;
                if skip >= a.bytes()?.len() {
                    a.release()?;
                    continue;
                }
            }
            let mut stream = Sound::open(a)?;
            stream.partial = skip;
            if target > 0 {
                stream.first_pts = stream.first_pts.max(target);
            }
            *sound = Some(stream);
        }
        sound.as_mut().unwrap().write(a, volume)?;
        if a.output.is_some() {
            break;
        }
    }
    Ok(())
}
// A movie whose sound can't be decoded still has a picture worth watching.
fn soundtrack(src: &Source, target: i64, state: &State) -> Option<Decoder> {
    Decoder::open(src, false, target, false).unwrap_or_else(|e| {
        mute(e, state);
        None
    })
}
fn mute(e: anyhow::Error, state: &State) {
    log::warn!("Continuing without sound: {e:#}");
    state.silent.store(true, Relaxed);
}
// Drop a lost stream and schedule a new one. The picture keeps its decoder.
fn recover(
    e: StreamLost,
    retry: &mut crate::playback::Retry,
    audio: &mut Option<Decoder>,
    sound: &mut Option<Sound>,
    pending_audio: &mut bool,
    state: &State,
) {
    *sound = None;
    if let Some(wait) = retry.after(Instant::now()) {
        log::warn!("{e}. Reopening the audio stream");
        thread::sleep(wait);
        *pending_audio = audio.is_some();
    } else {
        mute(e.into(), state);
        *audio = None;
        *pending_audio = false;
    }
}
fn play(
    app: &AndroidApp,
    state: &State,
    movie: &Movie,
    mut request: Request,
    sequence: &mut u64,
) -> Result<()> {
    let src = source(app, movie)?;
    let mut target = request.target;
    let mut video =
        Decoder::open(&src, true, target, state.hardware.load(Relaxed))?.context("no video")?;
    let mut duration = 0i64;
    unsafe {
        AMediaFormat_getInt64(video.format.0, c"durationUs".as_ptr(), &mut duration);
    }
    state.duration.store(duration.max(0), Relaxed);
    state.silent.store(false, Relaxed);
    let mut audio = soundtrack(&src, target, state);
    info!("Duration {duration} us");
    let mut sound: Option<Sound> = None;
    let mut pending_audio = false;
    let mut retry = crate::playback::Retry::default();
    let mut serial = *sequence;
    let mut loops = 0;
    let mut active = false;
    let mut now = target;
    state.clock.store(target, Relaxed);
    let mut last = Instant::now();
    let mut log_at = last;
    let mut base = serial;
    let mut last_pts = 0;
    let mut period = 41667;
    let mut reusable = Vec::new();
    while !state.stop.load(Relaxed) {
        if state.generation.load(Relaxed) != request.generation {
            // Reuse the configured video pipeline. Flush only after the codec
            // has emitted its first frame so the codec-specific data is retained.
            let mut pending = state.pending.lock().unwrap();
            if serial == base
                || pending.is_none_or(|r| r.index != request.index)
                || video.reader.is_some() != state.hardware.load(Relaxed)
            {
                break;
            }
            request = pending.take().unwrap();
            drop(pending);
            target = request.target;
            sound = None;
            video.reset(target)?;
            // Seek audio only after publishing the preview. A paused scrub
            // can issue many targets without needing to restart AAC at all.
            pending_audio = audio.is_some();
            base = serial;
            last_pts = 0;
            now = target;
            last = Instant::now();
            info!("SEEK reuse=true target={target}");
        }
        let playing = state.playing.load(Relaxed);
        if playing != active {
            if let Some(a) = sound.as_ref().filter(|a| !a.draining) {
                let result = unsafe {
                    if playing {
                        AAudioStream_requestStart(a.stream)
                    } else {
                        AAudioStream_requestPause(a.stream)
                    }
                };
                if result != 0 {
                    let e = StreamLost("transition", result);
                    recover(
                        e,
                        &mut retry,
                        &mut audio,
                        &mut sound,
                        &mut pending_audio,
                        state,
                    );
                    target = now;
                }
            }
            active = playing;
            last = Instant::now();
            info!("Playing {active}");
        }
        if !active && serial != base {
            thread::park_timeout(IDLE);
            continue;
        }
        if pending_audio && serial != base {
            drop(audio.take());
            audio = soundtrack(&src, target, state);
            pending_audio = false;
            last = Instant::now();
        }
        let delta = last.elapsed().as_micros() as i64;
        last = Instant::now();
        // Do not start the audio clock while the first video frame is still decoding.
        let ready = video.pump((serial == base).then_some(target))?;
        if serial == base && !ready {
            ensure!(!video.eos, "no video frame decoded");
            continue;
        }
        // An extractor seeks to a keyframe. Decode the intervening GOP on
        // this worker and publish one preview frame even when paused.
        if serial == base
            && target > 0
            && video.pts() < target - 1500
            && video.output.as_ref().is_some_and(|(_, b)| b.flags & 4 == 0)
        {
            video.release()?;
            continue;
        }
        if serial == base && target > 0 {
            now = now.max(video.pts());
        }
        let fed = match audio.as_mut().filter(|_| active && !pending_audio) {
            Some(a) => feed(a, &mut sound, target, state.volume.load(Relaxed)),
            None => Ok(()),
        };
        if let Err(e) = fed {
            match e.downcast::<StreamLost>() {
                Ok(e) => {
                    recover(
                        e,
                        &mut retry,
                        &mut audio,
                        &mut sound,
                        &mut pending_audio,
                        state,
                    );
                    // The new stream starts where the old one stopped.
                    target = now;
                }
                Err(e) => {
                    mute(e, state);
                    sound = None;
                    audio = None;
                }
            }
        }
        if let Some(s) = &mut sound {
            // Request a drain as soon as the final PCM sample is queued.
            // AAudio timestamps stop being valid in STOPPING, so finish
            // the last buffered fraction on the same monotonic clock.
            if !s.draining && audio.as_ref().is_some_and(|a| a.eos) {
                // A lost stream has nothing left to play, so its error changes nothing.
                unsafe { AAudioStream_requestStop(s.stream) };
                s.draining = true;
            }
            if s.draining {
                now += delta;
            } else {
                now = now.max(s.clock());
            }
        } else if active && !pending_audio && audio.as_ref().is_none_or(|a| a.eos) {
            now += delta;
        }
        state.clock.store(now, Relaxed);
        if ready && (serial == base || video.pts() <= now + 1500) {
            let pts = video.pts();
            let (l, picture) = if let Some(reader) = &video.reader {
                let (i, b) = video.output.take().context("no surface frame")?;
                video.eos = b.flags & 4 != 0;
                unsafe {
                    check(AMediaCodec_releaseOutputBuffer(video.codec, i, true))?;
                }
                let image = reader.acquire()?;
                let (width, height) = video.size;
                (
                    Layout {
                        width,
                        height,
                        stride: width,
                        rows: height,
                        hd: match video.format.int(c"color-standard", 0) {
                            1 => true,
                            2 | 4 => false,
                            _ => height >= 720,
                        },
                        full: video.format.int(c"color-range", 2) == 1,
                        semi: false,
                    },
                    Some(image),
                )
            } else {
                let l = video.format.layout()?;
                let size = l.size()?;
                let data = video.bytes()?;
                ensure!(
                    data.len() >= size,
                    "short YUV {} expected {size} {l:?}",
                    data.len()
                );
                reusable.clear();
                reusable.extend_from_slice(&data[..size]);
                video.release()?;
                (l, None)
            };
            if serial != base && pts > last_pts {
                period = pts - last_pts;
            }
            last_pts = pts;
            serial += 1;
            *sequence = serial;
            if serial == base + 1 {
                info!(
                    "PRESENT index={} target={target} pts={pts} active={active} disposable={}",
                    request.index, video.skipped
                );
            }
            let mut next = state.next.lock().unwrap();
            next.picture = picture;
            if next.picture.is_none() {
                std::mem::swap(&mut reusable, &mut next.bytes);
            } else {
                next.bytes.clear();
            }
            next.layout = l;
            next.pts = pts;
            next.serial = serial;
            next.generation = request.generation;
        }
        if log_at.elapsed() >= Duration::from_secs(5) {
            log_at = Instant::now();
            let (written, xruns) = sound.as_ref().map_or((0, 0), |s| {
                (s.written, unsafe { AAudioStream_getXRunCount(s.stream) })
            });
            info!("MEDIA loop={loops} serial={serial} pts={last_pts} clock={now} written={written} xruns={xruns} surface={}",video.reader.is_some());
        }
        let audio_end = sound
            .as_ref()
            .map_or(0, |s| s.first_pts + s.written * 1_000_000 / s.rate);
        if video.eos
            && !pending_audio
            && audio.as_ref().is_none_or(|a| a.eos)
            && now >= (last_pts + period).max(audio_end)
        {
            ensure!(serial > base, "no decoded frames");
            loops += 1;
            if let Some(a) = &sound {
                info!("AUDIO_END written={} xruns={}", a.written, unsafe {
                    AAudioStream_getXRunCount(a.stream)
                });
            }
            info!(
                "LOOP count={loops} frames={} clock={now} last_pts={last_pts}",
                serial - base
            );
            base = serial;
            sound = None;
            // Reopen AAC so the decoder sees the original priming samples.
            if audio.is_some() {
                drop(audio.take());
                audio = soundtrack(&src, 0, state);
            }
            video.reset(0)?;
            target = 0;
            last_pts = 0;
            now = 0;
            last = Instant::now();
        }
        let ahead = video
            .output
            .as_ref()
            .map(|(_, b)| b.presentationTimeUs - now);
        let buffered = sound.as_ref().map(|s| s.buffered);
        thread::park_timeout(crate::playback::rest(ahead, buffered));
    }
    Ok(())
}
