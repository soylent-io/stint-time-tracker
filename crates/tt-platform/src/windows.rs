//! Windows process identity (the user SID and session a process runs in) and window icons.
#![allow(unsafe_code)]

use std::io;
use std::ptr;
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXICON, SM_CXSMICON,
    SendMessageW, USER_DEFAULT_SCREEN_DPI, WM_SETICON,
};

/// Closes a handle on drop.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by us and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// String SID (`S-1-5-21-…`) of the user that process `pid` runs as;
/// `None` means this process.
pub fn process_user_sid(pid: Option<u32>) -> io::Result<String> {
    let opened;
    let process = match pid {
        // Pseudo handle: needs no closing.
        // SAFETY: no preconditions.
        None => unsafe { GetCurrentProcess() },
        Some(pid) => {
            // SAFETY: plain call; a null result is checked below.
            let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            opened = Handle(h);
            opened.0
        }
    };
    let mut token = ptr::null_mut();
    // SAFETY: `process` is a valid process handle; `token` is a valid out pointer.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = Handle(token);

    let mut len = 0u32;
    // Size query; fails with ERROR_INSUFFICIENT_BUFFER and sets `len`.
    // SAFETY: a null buffer with length 0 is allowed for the size query.
    unsafe { GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &raw mut len) };
    // u64 elements keep the buffer aligned for TOKEN_USER.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `len` writable bytes.
    if unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buf.as_mut_ptr().cast(),
            len,
            &raw mut len,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so `buf` starts with an initialized TOKEN_USER.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };

    let mut text = ptr::null_mut();
    // SAFETY: `user.User.Sid` points into `buf`, which is alive; `text` is a valid out pointer.
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &raw mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success `text` is a NUL-terminated UTF-16 string we must LocalFree.
    let sid = unsafe {
        let mut len = 0;
        while *text.add(len) != 0 {
            len += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        sid
    };
    Ok(sid)
}

/// Terminal Services session that process `pid` runs in.
pub fn process_session_id(pid: u32) -> io::Result<u32> {
    let mut session = 0;
    // SAFETY: `session` is a valid out pointer.
    if unsafe { ProcessIdToSessionId(pid, &raw mut session) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(session)
}

/// Sets the big (taskbar, Alt-Tab) and small (title bar) icons of window `hwnd` from
/// icon resource 1 of the exe, which the app's build script embeds with every size of
/// the app icon, at the sizes for the window's DPI; call again when that DPI changes.
/// winit registers its window class without an icon and sets at most the small one, and
/// the taskbar does not fall back to the exe's icon.
pub fn set_window_icon(hwnd: isize) -> io::Result<()> {
    // SAFETY: a null module name is this exe.
    set_icons(hwnd, unsafe { GetModuleHandleW(ptr::null()) }, 1)
}

/// Sets the icons of `hwnd` from icon resource `id` of `module`.
fn set_icons(hwnd: isize, module: HMODULE, id: u16) -> io::Result<()> {
    // SAFETY: plain call; an invalid window gives 0.
    let dpi = match unsafe { GetDpiForWindow(hwnd as _) } {
        0 => USER_DEFAULT_SCREEN_DPI,
        dpi => dpi,
    };
    // Icons are square.
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        // SAFETY: plain call.
        let size = unsafe { GetSystemMetricsForDpi(metric, dpi) };
        let icon = load_icon(module, id, size)?;
        // SAFETY: WM_SETICON takes the icon kind and handle; an invalid window is ignored.
        unsafe { SendMessageW(hwnd as _, WM_SETICON, kind as usize, icon) };
    }
    Ok(())
}

/// Icon resource `id` of `module` at `size`×`size`, loaded once and kept for the process, as
/// windows keep using it. Not `LR_SHARED`: that returns the first size loaded,
/// whatever size is asked for.
fn load_icon(module: HMODULE, id: u16, size: i32) -> io::Result<isize> {
    // (module, id, size) → icon handle.
    type Loaded = ((usize, u16, i32), isize);
    static ICONS: Mutex<Vec<Loaded>> = Mutex::new(Vec::new());
    let key = (module as usize, id, size);
    let mut icons = ICONS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&(_, icon)) = icons.iter().find(|(k, _)| *k == key) {
        return Ok(icon);
    }
    // SAFETY: plain call; `id` is passed as an integer resource name (MAKEINTRESOURCE),
    // and a null icon is checked below.
    let icon = unsafe {
        LoadImageW(
            module,
            ptr::without_provenance(id.into()),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    };
    if icon.is_null() {
        return Err(io::Error::last_os_error());
    }
    icons.push((key, icon as isize));
    Ok(icon as isize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_sid_by_pid_matches_current_process() {
        let me = process_user_sid(None).unwrap();
        assert!(me.starts_with("S-1-"), "{me}");
        assert_eq!(process_user_sid(Some(std::process::id())).unwrap(), me);
    }

    /// Only the app's exe embeds the icon; test binaries report it missing.
    #[test]
    fn window_icon_needs_the_exe_resource() {
        assert!(set_window_icon(0).is_err());
    }

    /// Width of the color bitmap of `icon`.
    fn icon_width(icon: isize) -> i32 {
        use windows_sys::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};
        let mut info = ICONINFO::default();
        let mut bitmap = BITMAP::default();
        // SAFETY: `icon` is a valid icon; the out pointers are valid, and GetIconInfo's
        // bitmaps are ours to delete.
        unsafe {
            assert_ne!(GetIconInfo(icon as _, &raw mut info), 0);
            let size = i32::try_from(size_of::<BITMAP>()).unwrap();
            assert_ne!(GetObjectW(info.hbmColor, size, (&raw mut bitmap).cast()), 0);
            DeleteObject(info.hbmColor);
            DeleteObject(info.hbmMask);
        }
        bitmap.bmWidth
    }

    /// Each icon kind gets its own size (icon 1 of shell32 has them all), not the first
    /// one loaded.
    #[test]
    fn icons_have_the_sizes_for_the_window_dpi() {
        use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WM_GETICON,
        };
        // SAFETY: plain calls with valid strings; the window is destroyed below.
        let (shell32, hwnd) = unsafe {
            let window = CreateWindowExW(
                0,
                windows_sys::w!("STATIC"),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            (LoadLibraryW(windows_sys::w!("shell32.dll")), window)
        };
        assert!(!shell32.is_null() && !hwnd.is_null());
        set_icons(hwnd as isize, shell32, 1).unwrap();
        // SAFETY: plain calls on the live window.
        unsafe {
            let dpi = GetDpiForWindow(hwnd);
            for (kind, cx) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
                let icon = SendMessageW(hwnd, WM_GETICON, kind as usize, 0);
                assert_eq!(icon_width(icon), GetSystemMetricsForDpi(cx, dpi), "{kind}");
            }
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn session_of_current_process() {
        assert!(process_session_id(std::process::id()).is_ok());
    }
}
