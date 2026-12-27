//! Start at login: `LaunchAgent` (macOS), `HKCU\...\Run` (Windows), XDG autostart (Linux).

use std::io;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;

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

/// The OS login items for the running executable, under `app_name`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn login_items(app_name: &str) -> io::Result<Box<dyn LoginItems>> {
    Ok(Box::new(desktop::AutoLaunchItems::for_current_exe(
        app_name,
    )?))
}

/// Phones have no login items.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn login_items(_: &str) -> io::Result<Box<dyn LoginItems>> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::desktop::desktop_exec_quoted;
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
