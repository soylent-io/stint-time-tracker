//! `UNUserNotificationCenter`.
#![allow(unsafe_code)]

use std::sync::{Once, mpsc};

use block2_06::{DynBlock, RcBlock};
use objc2_06::rc::Retained;
use objc2_06::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2_06::{AnyThread, define_class, msg_send};
use objc2_foundation_03::{NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationSettings,
    UNNotificationSound, UNTimeIntervalNotificationTrigger, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};

use super::{Later, Permission};

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "StintNotifications"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Without this, iOS shows nothing while the app is on screen.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }
    }
);

fn center() -> Retained<UNUserNotificationCenter> {
    static DELEGATE: Once = Once::new();
    let center = UNUserNotificationCenter::currentNotificationCenter();
    DELEGATE.call_once(|| {
        // SAFETY: NSObject's `init`.
        let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The center does not keep it.
        std::mem::forget(delegate);
    });
    center
}

fn add(id: &str, title: &str, body: &str, after: Option<f64>) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let trigger = after.map(|seconds| {
        UNTimeIntervalNotificationTrigger::triggerWithTimeInterval_repeats(seconds, false)
    });
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(id),
        &content,
        trigger.as_deref().map(|t| &**t),
    );
    center().addNotificationRequest_withCompletionHandler(&request, None);
}

// The signatures match Android, where these can fail.
#[allow(clippy::unnecessary_wraps)]
pub fn show(title: &str, body: &str) -> Result<(), String> {
    add("now", title, body, None);
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
pub fn schedule(notices: &[Later]) -> Result<(), String> {
    let center = center();
    center.removeAllPendingNotificationRequests();
    if notices.is_empty() {
        center.removeAllDeliveredNotifications();
    }
    for (i, n) in notices.iter().enumerate() {
        // Zero is not allowed.
        let after = n.after.as_secs_f64().max(0.1);
        add(&format!("later-{i}"), &n.title, &n.body, Some(after));
    }
    Ok(())
}

pub fn permission(_asked: bool) -> Result<Permission, String> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |settings: std::ptr::NonNull<UNNotificationSettings>| {
        // SAFETY: valid during the call.
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        let _ = tx.send(match status {
            UNAuthorizationStatus::NotDetermined => Permission::Unasked,
            UNAuthorizationStatus::Denied => Permission::Denied,
            _ => Permission::Granted,
        });
    });
    center().getNotificationSettingsWithCompletionHandler(&done);
    rx.recv().map_err(|e| e.to_string())
}

pub fn request() -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |_granted: Bool, _error: *mut NSError| {
        let _ = tx.send(());
    });
    center().requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &done,
    );
    rx.recv().map_err(|e| e.to_string())
}
