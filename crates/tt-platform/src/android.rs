//! Calls into Android's Java API.
#![allow(unsafe_code)]

use jni::objects::JObject;
use jni::{Env, JavaVM};

/// Runs `f` with the application context. Works on any thread. A Java
/// exception becomes an error.
pub fn with_context<T>(
    f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let context = ndk_context::android_context();
    // SAFETY: android-activity sets both before `android_main` and never
    // frees them.
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) };
    vm.attach_current_thread(|env| {
        // SAFETY: as above; the global reference is not deleted on drop.
        let context = unsafe { JObject::from_raw(env, context.context().cast()) };
        f(env, &context)
    })
    .map_err(|e: jni::errors::Error| e.to_string())
}
