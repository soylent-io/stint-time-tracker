//! The Android entry point, called by `NativeActivity`.
#![cfg(target_os = "android")]

use iced::android::AndroidApp;
use tt_core::dirs::AppDirs;
use tt_core::os::Os;

// `android-activity` declares it with the Rust ABI.
#[allow(unsafe_code, clippy::no_mangle_with_rust_abi)]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    // The home directory that `directories` finds is not writable.
    let files = app.internal_data_path();
    let activity = app.activity_as_ptr();
    iced::android::set_app(app.clone());
    if let Some(files) = files {
        // SAFETY: `app` keeps the reference to the activity.
        unsafe {
            tt_platform::android::during_activity(activity, || {
                // Failures are in the app log.
                let _ = tt_app::run_in(&AppDirs::from_base(Os::Android, &files, &files));
            });
        }
    }
    drop(app);
}
