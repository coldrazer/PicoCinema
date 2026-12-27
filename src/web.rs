//! A private Android display produces RGBA buffers. One worker waits for
//! producer fences and the XR thread only ever takes the latest ready image.
use crate::{
    panel::{Action, WEB_HEIGHT, WEB_SCALE, WEB_WIDTH},
    platform::with_activity,
    playback::{Frame, Layout},
    surface::Reader,
};
use android_activity::AndroidApp;
use anyhow::{Context, Result};
use jni::objects::{GlobalRef, JClass, JObject, JValue};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

pub struct Web {
    app: AndroidApp,
    bridge: GlobalRef,
    stop: Arc<AtomicBool>,
    latest: Arc<Mutex<Option<Frame>>>,
    pub frame: Frame,
    pub keys: bool,
    pub shift: bool,
    started: Instant,
    check: Instant,
    failed: bool,
    last_aim: [Option<[f32; 2]>; 2],
    moved: Instant,
}
impl Web {
    pub fn open(app: &AndroidApp) -> Result<Self> {
        let reader = Reader::web(WEB_WIDTH, WEB_HEIGHT)?;
        let bridge = with_activity(app, |env, act| {
            let loader = env
                .call_method(act, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
                .l()?;
            let name = env.new_string("dev.coldrazer.picocinema.WebBridge")?;
            let class = JClass::from(
                env.call_method(
                    loader,
                    "loadClass",
                    "(Ljava/lang/String;)Ljava/lang/Class;",
                    &[JValue::Object(&name)],
                )?
                .l()?,
            );
            // The local Surface has its own native window reference. Java
            // retains it until the UI thread finishes tearing down the display.
            let surface = unsafe {
                JObject::from_raw(
                    ndk_sys::ANativeWindow_toSurface(env.get_raw().cast(), reader.window).cast(),
                )
            };
            if surface.is_null() {
                return Err(jni::errors::Error::NullPtr("Web surface"));
            }
            let obj = env.new_object(
                class,
                "(Landroid/app/Activity;Landroid/view/Surface;III)V",
                &[
                    JValue::Object(act),
                    JValue::Object(&surface),
                    JValue::Int(WEB_WIDTH),
                    JValue::Int(WEB_HEIGHT),
                    JValue::Int(WEB_SCALE),
                ],
            )?;
            env.new_global_ref(obj)
        })
        .context("WebView bridge")?;
        let web = Self {
            app: app.clone(),
            bridge,
            stop: Arc::default(),
            latest: Arc::default(),
            frame: Frame::default(),
            keys: false,
            shift: false,
            started: Instant::now(),
            check: Instant::now(),
            failed: false,
            last_aim: [None; 2],
            moved: Instant::now(),
        };
        let stop = web.stop.clone();
        let latest = web.latest.clone();
        std::thread::Builder::new()
            .name("web-images".into())
            .spawn(move || {
                let mut serial = 0;
                while !stop.load(Relaxed) {
                    match reader.latest() {
                        Ok(Some(picture)) => {
                            serial += 1;
                            *latest.lock().unwrap() = Some(Frame {
                                picture: Some(picture),
                                serial,
                                layout: Layout {
                                    width: WEB_WIDTH as usize,
                                    height: WEB_HEIGHT as usize,
                                    full: true,
                                    ..Default::default()
                                },
                                ..Default::default()
                            });
                        }
                        Ok(None) => {}
                        Err(e) => {
                            log::error!("Web display: {e}");
                            stop.store(true, Relaxed);
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            })?;
        log::info!("Web Theater opened");
        Ok(web)
    }
    fn send(&self, command: &str, x: i32, y: i32) {
        with_activity(&self.app, |env, _| {
            let name = env.new_string(command)?;
            env.call_method(
                &self.bridge,
                "command",
                "(Ljava/lang/String;II)V",
                &[JValue::Object(&name), JValue::Int(x), JValue::Int(y)],
            )?;
            Ok(())
        });
    }
    pub fn act(&mut self, action: Action) {
        self.moved = Instant::now();
        match action {
            Action::Navigate("keys") => {
                self.keys = !self.keys;
                self.shift = false;
            }
            Action::Navigate("shift") => self.shift = !self.shift,
            Action::Navigate(cmd) => {
                if matches!(cmd, "home" | "back" | "enter" | "demo") {
                    self.keys = false;
                }
                self.send(cmd, 0, 0)
            }
            Action::Tap(x, y) => self.send("tap", x, y),
            Action::Type(c) => self.send("key", c as i32, 0),
            _ => {}
        }
    }
    // Keep a stationary reticle out of movies. Ignore small tracking tremors.
    pub fn pointers(&mut self, rays: [Option<[f32; 2]>; 2]) -> [Option<[f32; 2]>; 2] {
        if self
            .last_aim
            .iter()
            .zip(rays)
            .any(|(before, now)| match (*before, now) {
                (Some([x, y]), Some([a, b])) => (x - a).abs() > 5. || (y - b).abs() > 5.,
                _ => *before != now,
            })
        {
            self.last_aim = rays;
            self.moved = Instant::now();
        }
        if self.keys || self.moved.elapsed() < Duration::from_secs(4) {
            rays
        } else {
            [None; 2]
        }
    }
    pub fn receive(&mut self) -> Option<&'static str> {
        if let Ok(mut latest) = self.latest.try_lock() {
            if let Some(frame) = latest.take() {
                self.frame = frame;
            }
        }
        if self.check.elapsed() > Duration::from_millis(500) {
            self.check = Instant::now();
            self.failed = with_activity(&self.app, |env, _| {
                env.get_field(&self.bridge, "failed", "Z")?.z()
            })
            .unwrap_or(true);
        }
        if self.failed
            || self.stop.load(Relaxed)
            || (self.frame.serial == 0 && self.started.elapsed() > Duration::from_secs(12))
        {
            self.frame = Frame::default();
            Some("Web display unavailable. Select Local to return.")
        } else if self.frame.serial == 0 {
            Some("Opening Web Theater...")
        } else {
            None
        }
    }
}
impl Drop for Web {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        self.send("close", 0, 0);
        log::info!("Web Theater closed");
    }
}
