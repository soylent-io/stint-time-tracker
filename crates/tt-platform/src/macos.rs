//! macOS application hooks: Dock reopen, the app menu, focus hand-back and
//! the Dock icon (activation policy).
//!
//! winit owns the `NSApplicationDelegate` and does not expose the reopen and
//! terminate callbacks, so the methods are added to its delegate class at runtime.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};

use objc2::MainThreadMarker;
use objc2::encode::Encode;
use objc2::ffi;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::sel;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy, NSMenuItem,
    NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{NSProcessInfo, NSString, ns_string};

/// Events forwarded from the application delegate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    /// The user clicked the Dock icon (`applicationShouldHandleReopen:hasVisibleWindows:`).
    Reopen,
    /// Quit was requested by the app menu, Dock or logout (`applicationShouldTerminate:`).
    /// Answer with [`reply_to_terminate`] once shutdown work is done.
    TerminateRequested,
    /// "About" in the app menu.
    About,
    /// "Check for Updates…" in the app menu.
    CheckForUpdates,
    /// "Settings…" in the app menu.
    Settings,
}

/// `NSTerminateLater`
const TERMINATE_LATER: usize = 2;
const WINIT_DELEGATE_CLASS: &CStr = c"WinitApplicationDelegate";

type Handler = Box<dyn Fn(AppEvent) + Send + Sync>;
static HANDLER: OnceLock<Handler> = OnceLock::new();

fn emit(event: AppEvent) {
    if let Some(handler) = HANDLER.get() {
        handler(event);
    }
}

extern "C-unwind" fn should_handle_reopen(_: &AnyObject, _: Sel, _: &AnyObject, _: Bool) -> Bool {
    emit(AppEvent::Reopen);
    Bool::YES
}

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &AnyObject) -> usize {
    emit(AppEvent::TerminateRequested);
    TERMINATE_LATER
}

extern "C-unwind" fn show_about(_: &AnyObject, _: Sel, _: &AnyObject) {
    emit(AppEvent::About);
}

extern "C-unwind" fn check_for_updates(_: &AnyObject, _: Sel, _: &AnyObject) {
    emit(AppEvent::CheckForUpdates);
}

extern "C-unwind" fn show_settings(_: &AnyObject, _: Sel, _: &AnyObject) {
    emit(AppEvent::Settings);
}

/// Adds `imp` for `sel` to `class`. `types` is the Objective-C type encoding.
///
/// # Safety
/// `imp` must be an `extern "C-unwind"` function whose signature matches `types`.
unsafe fn add_method(class: &AnyClass, sel: Sel, imp: Imp, types: &str) {
    let types = CString::new(types).expect("encoding has no NUL");
    // SAFETY: valid class, selector and NUL-terminated encoding; the caller
    // guarantees the IMP matches the encoding.
    let added = unsafe {
        ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            sel,
            imp,
            types.as_ptr(),
        )
    };
    if !added.as_bool() {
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
    // SAFETY: each IMP is transmuted from an `extern "C-unwind"` fn with exactly the
    // argument and return types named in its encoding.
    unsafe {
        add_method(
            class,
            sel!(applicationShouldHandleReopen:hasVisibleWindows:),
            std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, Bool) -> Bool,
                Imp,
            >(should_handle_reopen),
            &format!("{b}{obj}{sel_}{obj}{b}"),
        );
        add_method(
            class,
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize, Imp>(
                should_terminate,
            ),
            &format!("{usize_}{obj}{sel_}{obj}"),
        );
        for (action, imp) in [
            (
                sel!(stintShowAbout:),
                show_about as extern "C-unwind" fn(&AnyObject, Sel, &AnyObject),
            ),
            (sel!(stintCheckForUpdates:), check_for_updates),
            (sel!(stintShowSettings:), show_settings),
        ] {
            add_method(
                class,
                action,
                std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &AnyObject), Imp>(imp),
                &format!("v{obj}{sel_}{obj}"),
            );
        }
    }
}

/// Adds "Check for Updates…" and "Settings…" to winit's app menu and lets
/// "About" send [`AppEvent::About`]. Call once the event loop runs, after
/// [`install_app_hooks`].
pub fn extend_app_menu() {
    let menu = MainThreadMarker::new().and_then(|mtm| {
        let bar = NSApplication::sharedApplication(mtm).mainMenu()?;
        Some((mtm, bar.itemAtIndex(0)?.submenu()?))
    });
    let Some((mtm, menu)) = menu else {
        tracing::warn!("app menu not found; it has no Settings");
        return;
    };
    // SAFETY: only compares the actions.
    let about = unsafe {
        menu.indexOfItemWithTarget_andAction(None, Some(sel!(orderFrontStandardAboutPanel:)))
    };
    let Some(item) = (about >= 0).then(|| menu.itemAtIndex(about)).flatten() else {
        tracing::warn!("About not found in the app menu; it has no Settings");
        return;
    };
    // Without a target, actions reach the application delegate.
    // SAFETY: the selectors are added to it, with the sender as argument.
    unsafe { item.setAction(Some(sel!(stintShowAbout:))) };
    let item = |title, action, key| unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), title, Some(action), key)
    };
    let updates = item(
        ns_string!("Check for Updates…"),
        sel!(stintCheckForUpdates:),
        ns_string!(""),
    );
    let settings = item(
        ns_string!("Settings…"),
        sel!(stintShowSettings:),
        ns_string!(","),
    );
    menu.insertItem_atIndex(&updates, about + 1);
    menu.insertItem_atIndex(&NSMenuItem::separatorItem(mtm), about + 2);
    menu.insertItem_atIndex(&settings, about + 3);
}

/// Lets a pending [`AppEvent::TerminateRequested`] proceed; the process then exits.
pub fn reply_to_terminate() {
    let Some(mtm) = MainThreadMarker::new() else {
        tracing::error!("reply_to_terminate called off the main thread");
        return;
    };
    NSApplication::sharedApplication(mtm).replyToApplicationShouldTerminate(true);
}

/// Names the app in "About", "Hide" and "Quit" of the app menu, otherwise
/// called like the executable. Call before the event loop builds the menu.
pub fn set_process_name(name: &str) {
    NSProcessInfo::processInfo().setProcessName(&NSString::from_str(name));
}

static PREVIOUS_APP: AtomicI32 = AtomicI32::new(0);

/// Records the frontmost app, so [`restore_frontmost_app`] can hand focus back.
pub fn remember_frontmost_app() {
    let pid = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map_or(0, |app| app.processIdentifier());
    PREVIOUS_APP.store(pid, Ordering::Relaxed);
}

/// Re-activates the app recorded by [`remember_frontmost_app`].
pub fn restore_frontmost_app() {
    let pid = PREVIOUS_APP.load(Ordering::Relaxed);
    if pid == 0 || pid == std::process::id().cast_signed() {
        return;
    }
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

/// The process id of the app in front, unless it is this one.
pub fn other_app_in_front() -> Option<i32> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let pid = app.processIdentifier();
    (pid > 0 && pid != std::process::id().cast_signed()).then_some(pid)
}

/// Asks macOS to bring the app with this process id to front; `false` if it
/// is gone.
pub fn activate_app(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .is_some_and(|app| app.activateWithOptions(NSApplicationActivationOptions::empty()))
}

/// This app is the active one.
pub fn is_active() -> bool {
    NSRunningApplication::currentApplication().isActive()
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
