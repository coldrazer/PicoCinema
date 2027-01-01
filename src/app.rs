use crate::{
    gpu::{Gpu, Renderer},
    media::Player,
    playback::Frame,
};
use ash::vk;
use std::sync::atomic::Ordering::Relaxed;

use std::time::{Duration, Instant};
const STEREO: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;

use android_activity::{AndroidApp, MainEvent, PollEvent};
use anyhow::{ensure, Context, Result};
use log::{error, info};
use openxr as xr;

#[no_mangle]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("PicoCinema")
            .with_max_level(log::LevelFilter::Info),
    );
    info!("PicoCinema starting");
    if let Err(e) = run(&app) {
        error!("XR session: {e:#}");
    }
}

fn run(app: &AndroidApp) -> Result<()> {
    let mut ready = false;
    let mut stopped = false;
    while !ready && !stopped {
        app.poll_events(None, |e| match e {
            PollEvent::Main(MainEvent::InitWindow { .. }) => ready = true,
            PollEvent::Main(MainEvent::Destroy) => stopped = true,
            _ => {}
        });
    }
    if stopped {
        return Ok(());
    }
    session_loop(app)
}
fn session_loop(app: &AndroidApp) -> Result<()> {
    let platform = unsafe { xr::AndroidPlatformInfo::new(app.vm_as_ptr(), app.activity_as_ptr()) };
    let entry = unsafe { xr::Entry::load(&platform) }.context("Khronos OpenXR loader")?;
    let available = entry.enumerate_extensions()?;
    info!(
        "OpenXR Vulkan1={} Vulkan2={} Android={}",
        available.khr_vulkan_enable,
        available.khr_vulkan_enable2,
        available.khr_android_create_instance
    );
    ensure!(
        available.khr_vulkan_enable2,
        "XR_KHR_vulkan_enable2 missing"
    );
    let mut exts = xr::ExtensionSet::default();
    exts.khr_android_create_instance = true;
    exts.khr_vulkan_enable2 = true;
    exts.bd_controller_interaction = available.bd_controller_interaction;
    exts.bd_ultra_controller_interaction = available.bd_ultra_controller_interaction;
    exts.khr_generic_controller = available.khr_generic_controller;
    let instance = entry.create_instance(
        &xr::ApplicationInfo {
            application_name: "PicoCinema",
            application_version: 6,
            engine_name: "PicoCinema",
            engine_version: 1,
            api_version: xr::Version::new(1, 0, 0),
        },
        &exts,
        &[],
        &platform,
    )?;
    let system = instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    info!(
        "runtime {:?} system {:?}",
        instance.properties()?,
        instance.system_properties(system)?
    );
    let gpu = Gpu::new(&instance, system).context("Vulkan initialization")?;
    // All child handles are dropped in reverse order, before the owning Vulkan device.
    let (session, mut waiter, mut stream) =
        unsafe { instance.create_session::<xr::Vulkan>(system, &gpu.binding()) }
            .context("OpenXR session")?;
    let mut controls = crate::controls::Controls::new(&session)?;

    let modes = instance.enumerate_environment_blend_modes(system, STEREO)?;
    let blend = modes
        .iter()
        .find(|&&m| m == xr::EnvironmentBlendMode::OPAQUE)
        .or(modes.first())
        .copied()
        .context("No blend modes")?;
    let space =
        session.create_reference_space(xr::ReferenceSpaceType::LOCAL, xr::Posef::IDENTITY)?;
    let sizes = instance.enumerate_view_configuration_views(system, STEREO)?;
    ensure!(sizes.len() == 2, "Expected two views");
    let width = sizes[0].recommended_image_rect_width;
    let height = sizes[0].recommended_image_rect_height;
    ensure!(
        width <= sizes[1].max_image_rect_width && height <= sizes[1].max_image_rect_height,
        "Incompatible eye extents"
    );
    let formats = session.enumerate_swapchain_formats()?;
    let format = [
        vk::Format::R8G8B8A8_SRGB,
        vk::Format::B8G8R8A8_SRGB,
        vk::Format::R8G8B8A8_UNORM,
        vk::Format::B8G8R8A8_UNORM,
    ]
    .into_iter()
    .find(|f| formats.contains(&(f.as_raw() as _)))
    .with_context(|| format!("No supported color format among {formats:?}"))?;
    info!("Stereo {width}x{height} per eye {format:?} blend={blend:?}");
    let mut swapchain = session
        .create_swapchain(&xr::SwapchainCreateInfo {
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT
                | xr::SwapchainUsageFlags::SAMPLED,
            format: format.as_raw() as _,
            sample_count: 1,
            width,
            height,
            face_count: 1,
            array_size: 2,
            mip_count: 1,
        })
        .context("Stereo swapchain")?;
    let images = swapchain.enumerate_images()?;
    let mut renderer = Renderer::new(&gpu, vk::Extent2D { width, height }, format, &images)
        .context("Graphics pipeline")?;
    let rect = xr::Rect2Di {
        offset: xr::Offset2Di { x: 0, y: 0 },
        extent: xr::Extent2Di {
            width: width as i32,
            height: height as i32,
        },
    };
    let mut buffer = xr::EventDataBuffer::new();
    let mut running = false;
    let mut focused = false;
    let (movies, initial) = crate::library::scan(
        [app.external_data_path(), app.internal_data_path()]
            .into_iter()
            .flatten(),
    );
    use crate::panel::{Action::*, Panel};
    use std::sync::Arc;
    let movies: Arc<[_]> = movies.into();
    info!("Library titles={}", movies.len());
    let mut panel = Panel::new(initial);
    let copied = app
        .external_data_path()
        .is_some_and(|dir| dir.join("force-yuv").is_file());
    let player = Player::start(
        app.clone(),
        movies.clone(),
        initial,
        gpu.external.is_some() && !copied,
    );
    let mut pending = None;
    let mut actions = Vec::with_capacity(8);
    let mut track = Arc::new(crate::library::Captions::default());
    let mut film = Frame::default();
    let mut web: Option<crate::web::Web> = None;
    let mut web_error = false;
    let mut capture = crate::capture::Capture::default();
    crate::platform::display_priority(app);
    let mut pacer = crate::pacing::Pacer::default();
    let mut busy = Duration::ZERO;
    let mut resumed = true;
    loop {
        let mut destroyed = false;

        let mut reset = false;
        let delay = if running { 0 } else { 15 };
        app.poll_events(Some(Duration::from_millis(delay)), |event| match event {
            PollEvent::Main(MainEvent::Destroy) => destroyed = true,
            PollEvent::Main(MainEvent::Resume { .. }) => resumed = true,
            PollEvent::Main(MainEvent::Pause) => resumed = false,
            PollEvent::Main(MainEvent::InputAvailable) => {
                if let Ok(mut input) = app.input_events_iter() {
                    while input.next(|event| {
                        use android_activity::{
                            input::{InputEvent, KeyAction},
                            InputStatus,
                        };
                        if let InputEvent::KeyEvent(key) = event {
                            use android_activity::input::Keycode;
                            let action = match key.key_code() {
                                Keycode::T => None,
                                Keycode::W => Some(Web),
                                Keycode::Escape if web.is_some() || web_error => Some(Web),
                                Keycode::Back if web.is_some() => Some(Navigate("back")),
                                Keycode::DpadLeft if web.is_some() => Some(Navigate("back")),
                                Keycode::DpadRight if web.is_some() => Some(Navigate("forward")),
                                Keycode::DpadUp if web.is_some() => Some(Navigate("up")),
                                Keycode::DpadDown if web.is_some() => Some(Navigate("down")),
                                Keycode::D if web.is_some() => Some(Navigate("demo")),
                                Keycode::H if web.is_some() => Some(Navigate("home")),
                                Keycode::R if web.is_some() => Some(Navigate("reload")),
                                Keycode::K if web.is_some() => Some(Navigate("keys")),
                                Keycode::Enter if web.is_some() => Some(Navigate("enter")),
                                Keycode::Space if web.is_some() => Some(Navigate("space")),
                                _ if web.is_some() || web_error => return InputStatus::Unhandled,
                                Keycode::Space | Keycode::MediaPlayPause => Some(Toggle),
                                Keycode::B => Some(Browser),
                                Keycode::H => Some(if panel.visible() { Hide } else { Show }),
                                Keycode::C => Some(Subtitles),
                                Keycode::M => Some(Mute),
                                Keycode::Enter | Keycode::DpadCenter => Some(Confirm),
                                Keycode::DpadLeft if panel.browsing => Some(Page(-1)),
                                Keycode::DpadRight if panel.browsing => Some(Page(1)),
                                Keycode::DpadUp if panel.browsing => Some(Move(-1)),
                                Keycode::DpadDown if panel.browsing => Some(Move(1)),
                                Keycode::DpadLeft | Keycode::MediaRewind => Some(Jump(-10)),
                                Keycode::DpadRight | Keycode::MediaFastForward => Some(Jump(10)),
                                Keycode::DpadUp => Some(Volume(10)),
                                Keycode::DpadDown => Some(Volume(-10)),
                                Keycode::R => Some(Seek(0)),
                                _ => return InputStatus::Unhandled,
                            };
                            if key.action() == KeyAction::Down && key.repeat_count() == 0 {
                                if let Some(a) = action {
                                    actions.push(a)
                                } else {
                                    reset = true
                                }
                            }
                            return InputStatus::Handled;
                        }
                        InputStatus::Unhandled
                    }) {}
                }
            }
            _ => {}
        });
        if destroyed {
            break;
        }
        while let Some(event) = instance.poll_event(&mut buffer)? {
            match event {
                xr::Event::SessionStateChanged(s) => {
                    info!("Session {:?}", s.state());
                    focused = s.state() == xr::SessionState::FOCUSED;
                    capture.reset();
                    match s.state() {
                        xr::SessionState::READY => {
                            session.begin(STEREO)?;
                            running = true;
                        }
                        xr::SessionState::STOPPING => {
                            session.end()?;
                            running = false;
                        }
                        xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => return Ok(()),
                        _ => {}
                    }
                }
                xr::Event::InstanceLossPending(_) => return Ok(()),
                _ => {}
            }
        }

        if reset {
            capture.reset();
            info!("Capture reset");
        }
        let can_play = focused && resumed && running;
        if !can_play && web.take().is_some() {
            // Closing the tab also stops WebAudio and background video.
            panel.paused = true;
            capture.reset();
        }
        player.0.playing.store(
            can_play && web.is_none() && !web_error && panel.playing(),
            Relaxed,
        );
        if !running {
            continue;
        }
        let before_wait = Instant::now();
        let state = waiter.wait()?;
        let after_wait = Instant::now();
        if state.should_render && can_play {
            let period =
                Duration::from_nanos(state.predicted_display_period.as_nanos().max(0) as u64);
            let deadline = pacer.deadline(after_wait, period, busy);
            if let Some(delay) = deadline.checked_duration_since(Instant::now()) {
                std::thread::sleep(delay);
            }
        } else {
            pacer = Default::default();
        }
        let paced = Instant::now();
        stream.begin()?;
        let time = state.predicted_display_time;
        if !state.should_render {
            capture.reset();
            stream.end(time, blend, &[])?;
            continue;
        }
        let (flags, eyes) = session.locate_views(STEREO, time, &space)?;
        let valid = xr::ViewStateFlags::ORIENTATION_VALID | xr::ViewStateFlags::POSITION_VALID;
        if eyes.len() != 2 || !flags.contains(valid) {
            capture.reset();
            stream.end(time, blend, &[])?;
            continue;
        }
        panel.now = player.0.clock.load(Relaxed);
        panel.duration = player.0.duration.load(Relaxed);
        panel.failed = player.0.failed.load(Relaxed);
        panel.silent = player.0.silent.load(Relaxed);
        let mut rays = [None; 2];
        if can_play {
            let input = controls.poll(
                &session,
                &space,
                time,
                eyes[0].pose,
                web.is_some() || web_error,
            );
            rays = input.map(|(pt, _)| pt);
            if let Some((pt, _)) = input.into_iter().find(|(_, click)| *click) {
                if web.is_some() || web_error {
                    actions.extend(panel.web_click(pt));
                } else {
                    actions.push(panel.click(pt));
                }
            }
            for action in actions.drain(..) {
                if action == Web {
                    capture.reset();
                    pending = None;
                    if web.take().is_some() || web_error {
                        web_error = false;
                        panel.act(Show, movies.len());
                    } else {
                        player.0.playing.store(false, Relaxed);
                        if gpu.external.is_some() {
                            match crate::web::Web::open(app) {
                                Ok(tab) => web = Some(tab),
                                Err(e) => error!("Web Theater: {e:#}"),
                            }
                        }
                        web_error = web.is_none();
                    }
                    continue;
                }
                if let Some(tab) = &mut web {
                    tab.act(action);
                    continue;
                }
                if web_error {
                    continue;
                }
                let old = panel.current;
                if let Some(target) = panel.act(action, movies.len()) {
                    if panel.current != old {
                        film = Frame::default();
                        player.0.duration.store(0, Relaxed);
                    }
                    pending = Some((Instant::now(), player.load(panel.current, target), target));
                }
                player.0.volume.store(panel.volume, Relaxed);
                player.0.playing.store(panel.playing(), Relaxed);
            }
        } else {
            actions.clear();
        }
        player.receive(&mut film);
        if let Ok(c) = player.0.captions.try_lock() {
            track = Arc::clone(&c);
        }
        let in_web = web.is_some() || web_error;
        let paused = !in_web && !panel.playing();
        let blank = Frame::default();
        let mut shown = if let Some(tab) = &mut web {
            let message = tab.receive();
            panel.web_paint(tab.pointers(rays), tab.keys, tab.shift, message);
            &tab.frame
        } else if web_error {
            panel.web_paint(
                rays,
                false,
                false,
                Some("Web display unavailable. Select Local to return."),
            );
            &blank
        } else {
            panel.paint(&movies, &track, rays);
            &film
        };
        let status = if in_web {
            0
        } else if panel.failed {
            2
        } else if film.serial == 0 {
            3
        } else {
            0
        };
        let index = swapchain.acquire_image()? as usize;
        swapchain.wait_image(xr::Duration::INFINITE)?;
        let start = Instant::now();

        if let Err(e) = renderer.prepare(shown) {
            if in_web {
                error!("Web Vulkan import failed: {e:#}");
                web = None;
                web_error = true;
            } else {
                log::warn!("Vulkan import failed: {e:#}. Retrying YUV");
                player.0.hardware.store(false, Relaxed);
                player.load(panel.current, panel.now);
                film = Frame::default();
            }
            shown = &blank;
        }
        let draw = renderer.draw(index, &eyes, shown, status, &panel.mesh.0);
        let drawn = Instant::now();
        let draw_ms = (drawn - start).as_secs_f64() * 1000.;
        swapchain.release_image()?;
        let gpu_ms = draw.context("Drawing eyes")?;
        let views = [0, 1].map(|i| {
            xr::CompositionLayerProjectionView::new()
                .pose(eyes[i].pose)
                .fov(eyes[i].fov)
                .sub_image(
                    xr::SwapchainSubImage::new()
                        .swapchain(&swapchain)
                        .image_array_index(i as u32)
                        .image_rect(rect),
                )
        });
        let layer = xr::CompositionLayerProjection::new()
            .space(&space)
            .views(&views);
        stream.end(time, blend, &[&layer])?;
        let end = Instant::now();
        busy = (end - paced).max(Duration::from_secs_f64(gpu_ms.unwrap_or(0.) * 0.001));
        if let Some((start, generation, target)) = pending {
            if film.generation == generation {
                info!(
                    "FIRST_SUBMIT index={} target={target} pts={} elapsed_us={} paused={paused}",
                    panel.current,
                    film.pts,
                    end.duration_since(start).as_micros()
                );
                pending = None;
            }
        }
        let clock = if in_web {
            0
        } else {
            player.0.clock.load(Relaxed)
        };
        if can_play && shown.serial > 0 {
            capture.record(
                end,
                in_web,
                crate::capture::Sample {
                    interval: 0.,
                    wait: (after_wait - before_wait).as_secs_f64() * 1000.,
                    after: (end - after_wait).as_secs_f64() * 1000.,
                    draw: draw_ms,
                    gpu: gpu_ms,
                    pacing: (paced - after_wait).as_secs_f64() * 1e3,
                    recorded: renderer.last_recorded,
                    serial: shown.serial,
                    ahb: shown.picture.is_some(),
                    host_video_bytes: shown.bytes.len(),
                    pts: shown.pts,
                    clock,
                    paused,
                },
                app,
            );
        }
        renderer.retire_previous(index)?;
    }
    Ok(())
}
