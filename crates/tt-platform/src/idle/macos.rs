//! macOS: `CGEventSourceSecondsSinceLastEventType`; sleep/wake from
//! `NSWorkspace`, screen lock from distributed notifications.
#![allow(unsafe_code)]

use std::ptr::NonNull;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSString,
};

use super::{IdleSource, SessionEvent};

const COMBINED_SESSION_STATE: i32 = 0;
const ANY_INPUT_EVENT: u32 = u32::MAX;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
}

pub(super) struct Idle;

impl IdleSource for Idle {
    fn idle_time(&mut self) -> Result<Duration, String> {
        // SAFETY: plain C function, no pointers; valid constants.
        let secs = unsafe {
            CGEventSourceSecondsSinceLastEventType(COMBINED_SESSION_STATE, ANY_INPUT_EVENT)
        };
        Ok(from_secs_f64(secs))
    }

    fn name(&self) -> &'static str {
        "CGEventSource"
    }
}

/// Seconds from the counter (NaN or negative = no idle time).
fn from_secs_f64(secs: f64) -> Duration {
    if secs.is_finite() && secs > 0.0 {
        Duration::from_secs_f64(secs)
    } else {
        Duration::ZERO
    }
}

const SCREEN_LOCKED: &str = "com.apple.screenIsLocked";
const SCREEN_UNLOCKED: &str = "com.apple.screenIsUnlocked";
const WILL_SLEEP: &str = "NSWorkspaceWillSleepNotification";
const DID_WAKE: &str = "NSWorkspaceDidWakeNotification";

/// Notification name → event.
pub(super) fn event_for(name: &str) -> Option<SessionEvent> {
    Some(match name {
        WILL_SLEEP => SessionEvent::Sleep,
        DID_WAKE => SessionEvent::Wake,
        SCREEN_LOCKED => SessionEvent::Lock,
        SCREEN_UNLOCKED => SessionEvent::Unlock,
        _ => return None,
    })
}

type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// Observers, removed from their centers on drop.
struct Observers {
    workspace: Retained<NSNotificationCenter>,
    workspace_tokens: Vec<Token>,
    distributed: Retained<NSDistributedNotificationCenter>,
    distributed_tokens: Vec<Token>,
}

impl Drop for Observers {
    fn drop(&mut self) {
        // SAFETY: each token came from that center's addObserver call.
        unsafe {
            for token in &self.workspace_tokens {
                self.workspace.removeObserver(token.as_ref());
            }
            for token in &self.distributed_tokens {
                self.distributed.removeObserver(token.as_ref());
            }
        }
    }
}

pub(super) fn watch_session(
    on_event: impl Fn(SessionEvent) + Send + Sync + 'static,
) -> Box<dyn std::any::Any> {
    let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
        // SAFETY: AppKit passes a valid notification.
        let name = unsafe { notification.as_ref().name() }.to_string();
        if let Some(event) = event_for(&name) {
            on_event(event);
        }
    });
    // SAFETY: documented Foundation/AppKit calls; the centers copy the block.
    unsafe {
        let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
        let workspace_tokens = [
            NSWorkspaceWillSleepNotification,
            NSWorkspaceDidWakeNotification,
        ]
        .into_iter()
        .map(|name| {
            workspace.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
        })
        .collect();
        let distributed = NSDistributedNotificationCenter::defaultCenter();
        let distributed_tokens = [SCREEN_LOCKED, SCREEN_UNLOCKED]
            .into_iter()
            .map(|name| {
                let name = NSString::from_str(name);
                distributed.addObserverForName_object_queue_usingBlock(
                    Some(&name),
                    None,
                    None,
                    &block,
                )
            })
            .collect();
        Box::new(Observers {
            workspace,
            workspace_tokens,
            distributed,
            distributed_tokens,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_names_map_to_events() {
        assert_eq!(event_for(WILL_SLEEP), Some(SessionEvent::Sleep));
        assert_eq!(event_for(DID_WAKE), Some(SessionEvent::Wake));
        assert_eq!(event_for(SCREEN_LOCKED), Some(SessionEvent::Lock));
        assert_eq!(event_for(SCREEN_UNLOCKED), Some(SessionEvent::Unlock));
        assert_eq!(event_for("NSWorkspaceScreensDidSleepNotification"), None);
    }

    #[test]
    fn counter_seconds_become_durations() {
        assert_eq!(from_secs_f64(12.5), Duration::from_millis(12_500));
        assert_eq!(from_secs_f64(-1.0), Duration::ZERO);
        assert_eq!(from_secs_f64(f64::NAN), Duration::ZERO);
    }

    #[test]
    fn idle_time_reads() {
        assert!(Idle.idle_time().is_ok());
    }
}
