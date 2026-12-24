#[cfg(target_os = "android")]
mod app;
#[cfg(target_os = "android")]
mod capture;
#[cfg(target_os = "android")]
mod controls;
#[cfg(target_os = "android")]
mod gpu;
#[cfg(target_os = "android")]
mod media;
#[cfg(target_os = "android")]
mod platform;
#[cfg(any(target_os = "android", test))]
mod playback;
#[cfg(any(target_os = "android", test))]
mod theater;
#[cfg(any(target_os = "android", test))]
mod view;
