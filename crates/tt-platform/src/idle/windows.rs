//! Windows: `GetLastInputInfo`; sleep/wake (`WM_POWERBROADCAST`) and lock
//! (`WM_WTSSESSION_CHANGE`) through a hidden window on its own thread.
#![allow(unsafe_code)]

use std::sync::OnceLock;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PBT_APMRESUMEAUTOMATIC,
    PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, PostThreadMessageW, RegisterClassW, WM_POWERBROADCAST,
    WM_QUIT, WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};

use super::{IdleSource, SessionEvent};

pub(super) struct Idle;

/// Milliseconds between two `GetTickCount` values; the `u32` counter wraps
/// after 49.7 days.
pub(super) fn idle_from_ticks(now: u32, last_input: u32) -> Duration {
    Duration::from_millis(u64::from(now.wrapping_sub(last_input)))
}

impl IdleSource for Idle {
    fn idle_time(&mut self) -> Result<Duration, String> {
        let mut info = LASTINPUTINFO {
            cbSize: u32::try_from(size_of::<LASTINPUTINFO>()).unwrap_or(0),
            dwTime: 0,
        };
        // SAFETY: `info` is a valid LASTINPUTINFO with its size set.
        if unsafe { GetLastInputInfo(&raw mut info) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: no arguments.
        let now = unsafe { GetTickCount() };
        Ok(idle_from_ticks(now, info.dwTime))
    }

    fn name(&self) -> &'static str {
        "GetLastInputInfo"
    }
}

/// Window message → event.
pub(super) fn event_for(message: u32, wparam: usize) -> Option<SessionEvent> {
    #[allow(clippy::cast_possible_truncation)] // event codes are small
    let code = wparam as u32;
    match (message, code) {
        (WM_POWERBROADCAST, PBT_APMSUSPEND) => Some(SessionEvent::Sleep),
        (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) => {
            Some(SessionEvent::Wake)
        }
        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => Some(SessionEvent::Lock),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK) => Some(SessionEvent::Unlock),
        _ => None,
    }
}

type Handler = Box<dyn Fn(SessionEvent) + Send + Sync>;
static HANDLER: OnceLock<Handler> = OnceLock::new();

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let (Some(event), Some(handler)) = (event_for(message, wparam), HANDLER.get()) {
        handler(event);
    }
    // SAFETY: forwarding the arguments we were called with.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Stops the window thread's message loop on drop.
struct Watch {
    thread: u32,
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: posting to a thread id we created.
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
    }
}

/// A hidden top-level window (message-only windows get no power broadcasts).
pub(super) fn watch_session(
    on_event: impl Fn(SessionEvent) + Send + Sync + 'static,
) -> Result<Box<dyn std::any::Any>, String> {
    if HANDLER.set(Box::new(on_event)).is_err() {
        return Err("session events are already watched".into());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("session-events".into())
        .spawn(move || {
            let class = widestring::u16cstr!("SessionEventsWindow");
            // SAFETY: documented Win32 calls with valid, NUL-terminated
            // strings; the window lives on this thread until WM_QUIT.
            unsafe {
                let instance = GetModuleHandleW(std::ptr::null());
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance,
                    lpszClassName: class.as_ptr(),
                    ..std::mem::zeroed()
                };
                RegisterClassW(&raw const wc);
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    instance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    let _ = tx.send(Err(std::io::Error::last_os_error().to_string()));
                    return;
                }
                if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) == 0 {
                    tracing::warn!(
                        error = %std::io::Error::last_os_error(),
                        "screen lock events unavailable"
                    );
                }
                let _ = tx.send(Ok(GetCurrentThreadId()));
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&raw const msg);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let thread = rx.recv().map_err(|e| e.to_string())??;
    Ok(Box::new(Watch { thread }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_math_survives_wraparound() {
        assert_eq!(idle_from_ticks(10_000, 4_000), Duration::from_secs(6));
        // Counter wrapped between last input and now.
        assert_eq!(
            idle_from_ticks(1_000, u32::MAX - 999),
            Duration::from_millis(2_000)
        );
    }

    #[test]
    fn messages_map_to_events() {
        let pb = |c: u32| event_for(WM_POWERBROADCAST, c as usize);
        let wts = |c: u32| event_for(WM_WTSSESSION_CHANGE, c as usize);
        assert_eq!(pb(PBT_APMSUSPEND), Some(SessionEvent::Sleep));
        assert_eq!(pb(PBT_APMRESUMEAUTOMATIC), Some(SessionEvent::Wake));
        assert_eq!(pb(PBT_APMRESUMESUSPEND), Some(SessionEvent::Wake));
        assert_eq!(wts(WTS_SESSION_LOCK), Some(SessionEvent::Lock));
        assert_eq!(wts(WTS_SESSION_UNLOCK), Some(SessionEvent::Unlock));
        assert_eq!(event_for(0x0010, 0), None);
    }
}
