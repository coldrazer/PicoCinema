//! A decoder produces GPU-readable images. The synchronous acquire waits for
//! its fence on the media worker, never on the OpenXR submission thread.
use anyhow::{ensure, Result};
use ndk_sys::*;
use std::{
    ptr::null_mut,
    sync::Arc,
    time::{Duration, Instant},
};

pub struct Reader {
    inner: *mut AImageReader,
    pub window: *mut ANativeWindow,
}
// A single worker acquires images per reader. Other threads retain ownership solely
// to delay reader destruction until the final AImage has been returned.
unsafe impl Send for Reader {}
unsafe impl Sync for Reader {}
impl Drop for Reader {
    fn drop(&mut self) {
        unsafe { AImageReader_delete(self.inner) }
    }
}

pub struct Picture {
    image: *mut AImage,
    pub buffer: *mut AHardwareBuffer,
    _owner: Arc<Reader>,
}
// Neither the image nor its buffer is mutated by Rust. Vulkan has a
// single submitting thread and pins the picture through its submission fence.
unsafe impl Send for Picture {}
unsafe impl Sync for Picture {}
impl Drop for Picture {
    fn drop(&mut self) {
        unsafe { AImage_delete(self.image) }
    }
}
impl Reader {
    pub fn new(w: i32, h: i32) -> Result<Arc<Self>> {
        Self::create(w, h, AIMAGE_FORMATS::AIMAGE_FORMAT_PRIVATE)
    }
    pub fn web(w: i32, h: i32) -> Result<Arc<Self>> {
        Self::create(w, h, AIMAGE_FORMATS::AIMAGE_FORMAT_RGBA_8888)
    }
    fn create(w: i32, h: i32, format: AIMAGE_FORMATS) -> Result<Arc<Self>> {
        unsafe {
            let mut inner = null_mut();
            let result = AImageReader_newWithUsage(
                w,
                h,
                format.0 as i32,
                AHardwareBuffer_UsageFlags::AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE.0,
                8,
                &mut inner,
            );
            ensure!(
                result.0 == 0 && !inner.is_null(),
                "ImageReader {}",
                result.0
            );
            let mut r = Self {
                inner,
                window: null_mut(),
            };
            ensure!(
                AImageReader_getWindow(inner, &mut r.window).0 == 0 && !r.window.is_null(),
                "ImageReader window"
            );
            Ok(Arc::new(r))
        }
    }
    pub fn acquire(self: &Arc<Self>) -> Result<Arc<Picture>> {
        let start = Instant::now();
        unsafe {
            let mut image = null_mut();
            loop {
                let result = AImageReader_acquireNextImage(self.inner, &mut image);
                if result.0 == 0 && !image.is_null() {
                    break;
                }
                ensure!(
                    result.0 == media_status_t::AMEDIA_IMGREADER_NO_BUFFER_AVAILABLE.0
                        && start.elapsed() < Duration::from_millis(300),
                    "acquire image {}",
                    result.0
                );
                std::thread::sleep(Duration::from_micros(150));
            }
            self.wrap(image)
        }
    }
    pub fn latest(self: &Arc<Self>) -> Result<Option<Arc<Picture>>> {
        unsafe {
            let mut image = null_mut();
            let result = AImageReader_acquireLatestImage(self.inner, &mut image);
            if result.0 == media_status_t::AMEDIA_IMGREADER_NO_BUFFER_AVAILABLE.0 {
                return Ok(None);
            }
            ensure!(result.0 == 0 && !image.is_null(), "web image {}", result.0);
            self.wrap(image).map(Some)
        }
    }
    fn wrap(self: &Arc<Self>, image: *mut AImage) -> Result<Arc<Picture>> {
        unsafe {
            let mut p = Picture {
                image,
                buffer: null_mut(),
                _owner: self.clone(),
            };
            ensure!(
                AImage_getHardwareBuffer(image, &mut p.buffer).0 == 0 && !p.buffer.is_null(),
                "missing hardware buffer"
            );
            Ok(Arc::new(p))
        }
    }
}
