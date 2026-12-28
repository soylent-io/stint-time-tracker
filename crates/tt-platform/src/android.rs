//! Calls into Android's Java API.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::sync::Mutex;

use jni::objects::JObject;
use jni::{Env, JavaVM};

/// The address of a global reference to the activity while one runs.
static ACTIVITY: Mutex<Option<usize>> = Mutex::new(None);

/// Runs `f` with the application context. Works on any thread. A Java
/// exception becomes an error.
pub fn with_context<T>(
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let context = ndk_context::android_context();
    // SAFETY: android-activity sets the context before `android_main` and
    // never frees it.
    unsafe { with_object(context.context(), f) }
}

/// Like [`with_context`] with the activity, for what needs one.
pub(crate) fn with_activity<T>(
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let activity = ACTIVITY.lock().unwrap();
    let activity = activity.as_ref().ok_or("no activity runs")?;
    // SAFETY: `during_activity` keeps it valid while the lock is held.
    unsafe { with_object(*activity as *mut c_void, f) }
}

/// Lets this crate use the activity while `run` runs.
///
/// # Safety
///
/// `activity` is a JNI global reference to an `Activity`, valid until `run`
/// returns.
pub unsafe fn during_activity(activity: *mut c_void, run: impl FnOnce()) {
    *ACTIVITY.lock().unwrap() = Some(activity as usize);
    run();
    *ACTIVITY.lock().unwrap() = None;
}

/// # Safety
///
/// `object` is a JNI global reference, valid during the call.
unsafe fn with_object<T>(
    object: *mut c_void,
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    // SAFETY: android-activity sets the VM before `android_main`.
    let vm = unsafe { JavaVM::from_raw(ndk_context::android_context().vm().cast()) };
    vm.attach_current_thread(|env| {
        // SAFETY: as above; the global reference is not deleted on drop.
        let object = unsafe { JObject::from_raw(env, object.cast()) };
        f(env, &object)
    })
    .map_err(|e: jni::errors::Error| e.to_string())
}
