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
            application_version: 2,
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
    let controls = crate::controls::Controls::new(&session)?;
    let mut held = false;
    let mut paused = false;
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
    let player = Player::start(app.clone());
    let mut film = Frame::default();
    let mut capture = crate::capture::Capture::default();
    crate::platform::display_priority(app);
    let mut resumed = true;
    loop {
        let mut destroyed = false;
        let mut toggle = false;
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
                            if matches!(
                                key.key_code(),
                                Keycode::Space | Keycode::MediaPlayPause | Keycode::T
                            ) {
                                if key.action() == KeyAction::Down && key.repeat_count() == 0 {
                                    if key.key_code() == Keycode::T {
                                        reset = true;
                                    } else {
                                        toggle = true;
                                    }
                                }
                                return InputStatus::Handled;
                            }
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
        if toggle {
            paused = !paused;
        }
        if reset {
            capture.reset();
            info!("Capture reset");
        }
        let can_play = focused && resumed && running;
        player.0.playing.store(can_play && !paused, Relaxed);
        if !running {
            continue;
        }
        let before_wait = Instant::now();
        let state = waiter.wait()?;
        let after_wait = Instant::now();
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
        if can_play {
            let pressed = controls.pressed(&session);
            if pressed && !held {
                paused = !paused;
                player.0.playing.store(!paused, Relaxed);
            }
            held = pressed;
        }
        player.receive(&mut film);
        let status = if player.0.failed.load(Relaxed) {
            2
        } else if paused {
            1
        } else if film.serial == 0 {
            3
        } else {
            0
        };
        let index = swapchain.acquire_image()? as usize;
        swapchain.wait_image(xr::Duration::INFINITE)?;
        let start = Instant::now();

        let draw = renderer.draw(index, &eyes, &film, status);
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
        let clock = player.0.clock.load(Relaxed);
        if can_play && film.serial > 0 {
            capture.record(
                end,
                crate::capture::Sample {
                    interval: 0.,
                    wait: (after_wait - before_wait).as_secs_f64() * 1000.,
                    after: (end - after_wait).as_secs_f64() * 1000.,
                    draw: draw_ms,
                    gpu: gpu_ms,
                    serial: film.serial,
                    pts: film.pts,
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
