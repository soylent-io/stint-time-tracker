//! Time to finish work after the user left the app.

/// iOS suspends an app seconds after the user leaves it; while this exists,
/// it waits (for about half a minute). Elsewhere a no-op.
#[derive(Debug)]
pub struct ExtraTime {
    #[cfg(target_os = "ios")]
    task: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl ExtraTime {
    /// On iOS only from the main thread, like dropping it.
    pub fn begin() -> Self {
        Self {
            #[cfg(target_os = "ios")]
            task: ios::begin(),
        }
    }
}

impl Drop for ExtraTime {
    fn drop(&mut self) {
        #[cfg(target_os = "ios")]
        ios::end(&self.task);
    }
}

#[cfg(target_os = "ios")]
mod ios {
    #![allow(unsafe_code)]

    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use block2_06::RcBlock;
    use objc2_06::MainThreadMarker;
    use objc2_ui_kit::{UIApplication, UIBackgroundTaskInvalid};

    pub fn begin() -> Arc<AtomicUsize> {
        // SAFETY: a constant.
        let none = unsafe { UIBackgroundTaskInvalid };
        let task = Arc::new(AtomicUsize::new(none));
        if let Some(main) = MainThreadMarker::new() {
            let expired = {
                let task = task.clone();
                // iOS ends the app if the task outlives this call.
                RcBlock::new(move || end(&task))
            };
            let id = UIApplication::sharedApplication(main)
                .beginBackgroundTaskWithExpirationHandler(Some(&expired));
            task.store(id, Ordering::Relaxed);
        }
        task
    }

    pub fn end(task: &AtomicUsize) {
        // SAFETY: a constant.
        let none = unsafe { UIBackgroundTaskInvalid };
        let id = task.swap(none, Ordering::Relaxed);
        if id != none
            && let Some(main) = MainThreadMarker::new()
        {
            UIApplication::sharedApplication(main).endBackgroundTask(id);
        }
    }
}
