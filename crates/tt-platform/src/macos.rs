//! macOS application hooks: Dock reopen, app-menu Quit, focus hand-back and
//! the Dock icon (activation policy).
//!
//! winit owns the `NSApplicationDelegate` and does not expose the reopen and
//! terminate callbacks, so the methods are added to its delegate class at runtime.
#![allow(unsafe_code)]

use std::ffi::CString;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};

use objc2::encode::Encode;
use objc2::ffi;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
use objc2::sel;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSRunningApplication, NSWorkspace,
};
use objc2_foundation::MainThreadMarker;

/// Events forwarded from the application delegate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    /// The user clicked the Dock icon (`applicationShouldHandleReopen:hasVisibleWindows:`).
    Reopen,
    /// Quit was requested by the app menu, Dock or logout (`applicationShouldTerminate:`).
    /// Answer with [`reply_to_terminate`] once shutdown work is done.
    TerminateRequested,
}

/// `NSTerminateLater`
const TERMINATE_LATER: usize = 2;
const WINIT_DELEGATE_CLASS: &str = "WinitApplicationDelegate";

type Handler = Box<dyn Fn(AppEvent) + Send + Sync>;
static HANDLER: OnceLock<Handler> = OnceLock::new();

fn emit(event: AppEvent) {
    if let Some(handler) = HANDLER.get() {
        handler(event);
    }
}

extern "C" fn should_handle_reopen(_: &AnyObject, _: Sel, _: &AnyObject, _: Bool) -> Bool {
    emit(AppEvent::Reopen);
    Bool::YES
}

extern "C" fn should_terminate(_: &AnyObject, _: Sel, _: &AnyObject) -> usize {
    emit(AppEvent::TerminateRequested);
    TERMINATE_LATER
}

/// Adds `imp` for `sel` to `class`. `types` is the Objective-C type encoding.
///
/// # Safety
/// `imp` must be an `extern "C"` function whose signature matches `types`.
unsafe fn add_method(class: &AnyClass, sel: Sel, imp: ffi::IMP, types: &str) {
    let types = CString::new(types).expect("encoding has no NUL");
    // SAFETY: valid class, selector and NUL-terminated encoding; the caller
    // guarantees the IMP matches the encoding.
    let added = unsafe {
        ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut().cast(),
            sel.as_ptr().cast(),
            imp,
            types.as_ptr(),
        )
    };
    if added == ffi::NO {
        tracing::warn!(
            ?sel,
            "application delegate already implements method; hook skipped"
        );
    }
}

/// Adds the hooks to winit's application delegate. Call once, after the event
/// loop exists (e.g. from iced's boot).
pub fn install_app_hooks(handler: impl Fn(AppEvent) + Send + Sync + 'static) {
    if HANDLER.set(Box::new(handler)).is_err() {
        return;
    }
    let Some(class) = AnyClass::get(WINIT_DELEGATE_CLASS) else {
        tracing::warn!("winit application delegate not found; Dock reopen and Quit hooks disabled");
        return;
    };
    let (obj, sel_, b, usize_) = (
        <&AnyObject>::ENCODING,
        Sel::ENCODING,
        Bool::ENCODING,
        usize::ENCODING,
    );
    // SAFETY: each IMP is transmuted from an `extern "C"` fn with exactly the
    // argument and return types named in its encoding.
    unsafe {
        add_method(
            class,
            sel!(applicationShouldHandleReopen:hasVisibleWindows:),
            Some(std::mem::transmute::<
                extern "C" fn(&AnyObject, Sel, &AnyObject, Bool) -> Bool,
                unsafe extern "C" fn(),
            >(should_handle_reopen)),
            &format!("{b}{obj}{sel_}{obj}{b}"),
        );
        add_method(
            class,
            sel!(applicationShouldTerminate:),
            Some(std::mem::transmute::<
                extern "C" fn(&AnyObject, Sel, &AnyObject) -> usize,
                unsafe extern "C" fn(),
            >(should_terminate)),
            &format!("{usize_}{obj}{sel_}{obj}"),
        );
    }
}

/// Lets a pending [`AppEvent::TerminateRequested`] proceed; the process then exits.
pub fn reply_to_terminate() {
    let Some(mtm) = MainThreadMarker::new() else {
        tracing::error!("reply_to_terminate called off the main thread");
        return;
    };
    // SAFETY: documented NSApplication method, called on the main thread.
    unsafe { NSApplication::sharedApplication(mtm).replyToApplicationShouldTerminate(true) };
}

static PREVIOUS_APP: AtomicI32 = AtomicI32::new(0);

/// Records the frontmost app, so [`restore_frontmost_app`] can hand focus back.
pub fn remember_frontmost_app() {
    // SAFETY: NSWorkspace queries are thread-safe.
    let pid = unsafe {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map_or(0, |app| app.processIdentifier())
    };
    PREVIOUS_APP.store(pid, Ordering::Relaxed);
}

/// Re-activates the app recorded by [`remember_frontmost_app`].
pub fn restore_frontmost_app() {
    let pid = PREVIOUS_APP.load(Ordering::Relaxed);
    if pid == 0 || pid == std::process::id().cast_signed() {
        return;
    }
    // SAFETY: documented NSRunningApplication methods.
    unsafe {
        let app: Option<Retained<NSRunningApplication>> =
            NSRunningApplication::runningApplicationWithProcessIdentifier(pid);
        if let Some(app) = app {
            app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }
}

/// Shows or hides the Dock icon (`Regular` / `Accessory` activation policy).
/// `activate` brings the app to front, so a window opened next gets focus.
pub fn set_dock_icon(visible: bool, activate: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        tracing::error!("set_dock_icon called off the main thread");
        return;
    };
    let policy = if visible {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    let app = NSApplication::sharedApplication(mtm);
    if !app.setActivationPolicy(policy) {
        tracing::warn!(?policy, "activation policy not changed");
    }
    if activate {
        #[allow(deprecated)] // replacement `activate` needs macOS 14
        app.activateIgnoringOtherApps(true);
    }
}
