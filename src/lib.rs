#[cfg(target_os = "android")]
mod app;
#[cfg(target_os = "android")]
mod capture;
#[cfg(target_os = "android")]
mod controls;
#[cfg(target_os = "android")]
mod gpu;
#[cfg(any(target_os = "android", test))]
mod library;
#[cfg(target_os = "android")]
mod media;
#[cfg(any(target_os = "android", test))]
mod pacing;
#[cfg(any(target_os = "android", test))]
mod panel;
#[cfg(target_os = "android")]
mod platform;
#[cfg(any(target_os = "android", test))]
mod playback;
#[cfg(target_os = "android")]
mod surface;
#[cfg(any(target_os = "android", test))]
mod theater;
#[cfg(any(target_os = "android", test))]
mod view;
#[cfg(target_os = "android")]
mod web;
