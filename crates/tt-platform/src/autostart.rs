//! Start at login: `LaunchAgent` (macOS), `HKCU\...\Run` (Windows), XDG autostart (Linux).

use std::io;

/// OS login-item registration.
pub trait LoginItems {
    fn is_registered(&self) -> io::Result<bool>;
    fn register(&self) -> io::Result<()>;
    fn unregister(&self) -> io::Result<()>;
}

/// What [`reconcile`] changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reconciled {
    Unchanged,
    Registered,
    Unregistered,
}

/// Makes the OS registration match the setting, which is the source of truth.
/// An existing registration is rewritten, so it follows a moved executable.
pub fn reconcile(desired: bool, items: &dyn LoginItems) -> io::Result<Reconciled> {
    match (desired, items.is_registered()?) {
        (true, registered) => items.register().map(|()| {
            if registered {
                Reconciled::Unchanged
            } else {
                Reconciled::Registered
            }
        }),
        (false, true) => items.unregister().map(|()| Reconciled::Unregistered),
        (false, false) => Ok(Reconciled::Unchanged),
    }
}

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
fn desktop_exec_quoted(arg: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct FakeItems {
        registered: Cell<bool>,
        broken: bool,
        calls: RefCell<Vec<&'static str>>,
    }

    impl LoginItems for FakeItems {
        fn is_registered(&self) -> io::Result<bool> {
            if self.broken {
                return Err(io::Error::other("denied"));
            }
            Ok(self.registered.get())
        }
        fn register(&self) -> io::Result<()> {
            self.calls.borrow_mut().push("register");
            self.registered.set(true);
            Ok(())
        }
        fn unregister(&self) -> io::Result<()> {
            self.calls.borrow_mut().push("unregister");
            self.registered.set(false);
            Ok(())
        }
    }

    fn fake(registered: bool) -> FakeItems {
        let items = FakeItems::default();
        items.registered.set(registered);
        items
    }

    #[test]
    fn enabled_and_missing_registers() {
        let items = fake(false);
        assert_eq!(reconcile(true, &items).unwrap(), Reconciled::Registered);
        assert_eq!(*items.calls.borrow(), ["register"]);
        assert!(items.registered.get());
    }

    #[test]
    fn disabled_and_present_unregisters() {
        let items = fake(true);
        assert_eq!(reconcile(false, &items).unwrap(), Reconciled::Unregistered);
        assert_eq!(*items.calls.borrow(), ["unregister"]);
    }

    #[test]
    fn absent_and_disabled_is_left_alone() {
        let items = fake(false);
        assert_eq!(reconcile(false, &items).unwrap(), Reconciled::Unchanged);
        assert!(items.calls.borrow().is_empty());
    }

    #[test]
    fn present_and_enabled_is_rewritten_for_the_current_path() {
        let items = fake(true);
        assert_eq!(reconcile(true, &items).unwrap(), Reconciled::Unchanged);
        assert_eq!(*items.calls.borrow(), ["register"]);
    }

    #[test]
    fn desktop_exec_path_is_quoted_and_escaped() {
        assert_eq!(
            desktop_exec_quoted("/home/a b/My Apps/stint"),
            r#""/home/a b/My Apps/stint""#
        );
        assert_eq!(
            desktop_exec_quoted(r#"/x/$a"`\100%"#),
            r#""/x/\\$a\\"\\`\\\\100%%""#
        );
    }

    #[test]
    fn errors_propagate() {
        let items = FakeItems {
            broken: true,
            ..FakeItems::default()
        };
        assert!(reconcile(true, &items).is_err());
        assert!(items.calls.borrow().is_empty());
    }
}
