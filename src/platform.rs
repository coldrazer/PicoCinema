//! Android services accessed from Rust through the OS-provided NativeActivity.
use android_activity::AndroidApp;
use jni::{
    errors::Result,
    objects::{JObject, JValue},
    JNIEnv, JavaVM,
};
pub(crate) fn with_activity<T>(
    app: &AndroidApp,
    call: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>,
) -> Option<T> {
    // AndroidApp owns the global Activity reference and VM for this call.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let obj = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    match env.with_local_frame(16, |env| call(env, &obj)) {
        Ok(v) => Some(v),
        Err(e) => {
            log::warn!("Android service: {e}");
            let _ = env.exception_clear();
            None
        }
    }
}
// android_main also performs all Vulkan queue submissions. Request the
// platform's display priority once, leaving driver and runtime threads alone.
pub fn display_priority(app: &AndroidApp) {
    with_activity(app, |env, _| {
        let process = env.find_class("android/os/Process")?;
        let priority = env
            .get_static_field(&process, "THREAD_PRIORITY_DISPLAY", "I")?
            .i()?;
        env.call_static_method(
            &process,
            "setThreadPriority",
            "(I)V",
            &[JValue::Int(priority)],
        )?;
        log::info!("Requested Android display priority {priority}");
        Ok(())
    });
}
