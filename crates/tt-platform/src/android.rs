//! The app's Android activity.
#![allow(unsafe_code)]

use std::sync::{Mutex, PoisonError};

use android_activity::AndroidApp;
use jni::objects::JObject;
use jni::{JavaVM, jni_sig, jni_str};

static APP: Mutex<Option<AndroidApp>> = Mutex::new(None);

/// Call it first in `android_main`.
pub fn set_app(app: AndroidApp) {
    *APP.lock().unwrap_or_else(PoisonError::into_inner) = Some(app);
}

/// Shows the previous app, as Back does at an app's first screen, but keeps
/// the activity.
pub fn move_to_back() -> Result<(), String> {
    let app = APP
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .ok_or("no activity")?;
    // SAFETY: `app` holds the VM and, until dropped, the activity.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| {
        // SAFETY: as above; the reference is not deleted on drop.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        env.call_method(
            &activity,
            jni_str!("moveTaskToBack"),
            jni_sig!("(Z)Z"),
            &[true.into()],
        )
        .map(drop)
    })
    .map_err(|e: jni::errors::Error| e.to_string())
}
