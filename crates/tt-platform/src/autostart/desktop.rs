//! Login items through the `auto-launch` crate.

use std::io;

use super::LoginItems;

/// [`LoginItems`] backed by the `auto-launch` crate, registering the running executable.
pub struct AutoLaunchItems(auto_launch::AutoLaunch);

impl AutoLaunchItems {
    pub fn for_current_exe(app_name: &str) -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let exe = exe
            .to_str()
            .ok_or_else(|| io::Error::other("executable path is not UTF-8"))?;
        auto_launch::AutoLaunchBuilder::new()
            .set_app_name(app_name)
            .set_app_path(&launch_path(exe))
            .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
            .set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser)
            .set_linux_launch_mode(auto_launch::LinuxLaunchMode::XdgAutostart)
            .build()
            .map(Self)
            .map_err(io::Error::other)
    }
}

/// `auto-launch` writes the path unquoted into the Windows Run key and the
/// desktop entry's `Exec=` line; quote it there. macOS takes it verbatim.
fn launch_path(exe: &str) -> String {
    if cfg!(windows) {
        format!("\"{exe}\"")
    } else if cfg!(target_os = "macos") {
        exe.to_owned()
    } else {
        desktop_exec_quoted(exe)
    }
}

/// Quotes an `Exec=` argument per the Desktop Entry spec (the `\\` doubling
/// is the string-value escape applied on top of the quoting rules).
pub(super) fn desktop_exec_quoted(arg: &str) -> String {
    let mut out = String::from("\"");
    for c in arg.chars() {
        match c {
            '"' | '`' | '$' => out.extend(['\\', '\\', c]),
            '\\' => out.push_str("\\\\\\\\"),
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl LoginItems for AutoLaunchItems {
    fn is_registered(&self) -> io::Result<bool> {
        self.0.is_enabled().map_err(io::Error::other)
    }
    fn register(&self) -> io::Result<()> {
        self.0.enable().map_err(io::Error::other)
    }
    fn unregister(&self) -> io::Result<()> {
        self.0.disable().map_err(io::Error::other)
    }
}
