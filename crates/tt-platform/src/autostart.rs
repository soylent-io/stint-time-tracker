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
pub fn reconcile(desired: bool, items: &dyn LoginItems) -> io::Result<Reconciled> {
    match (desired, items.is_registered()?) {
        (true, false) => items.register().map(|()| Reconciled::Registered),
        (false, true) => items.unregister().map(|()| Reconciled::Unregistered),
        _ => Ok(Reconciled::Unchanged),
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
            .set_app_path(exe)
            .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
            .set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser)
            .set_linux_launch_mode(auto_launch::LinuxLaunchMode::XdgAutostart)
            .build()
            .map(Self)
            .map_err(io::Error::other)
    }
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
    fn matching_state_is_left_alone() {
        for state in [true, false] {
            let items = fake(state);
            assert_eq!(reconcile(state, &items).unwrap(), Reconciled::Unchanged);
            assert!(items.calls.borrow().is_empty());
        }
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
