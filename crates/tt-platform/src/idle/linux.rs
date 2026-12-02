//! Linux idle sources, tried in order: Wayland `ext-idle-notify-v1`, GNOME
//! Mutter `IdleMonitor`, `org.freedesktop.ScreenSaver` (Wayland sessions);
//! the `XScreenSaver` extension, then the D-Bus ones (X11 sessions). Sleep
//! and lock come from logind on the system bus.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_callback, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1, ext_idle_notifier_v1,
};
use x11rb::connection::Connection as _;
use x11rb::protocol::screensaver::ConnectionExt as _;

use super::{IdleSource, SessionEvent};

type Source = Box<dyn IdleSource>;
/// A named attempt to open a source.
type Probe = (&'static str, Box<dyn FnOnce() -> Result<Source, String>>);

pub(super) fn idle_source(threshold: Duration) -> Result<Source, String> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    first_available(source_order(wayland, threshold))
}

/// The first source whose probe succeeds; otherwise every reason, in order.
fn first_available(probes: Vec<Probe>) -> Result<Source, String> {
    let mut reasons = Vec::new();
    for (name, probe) in probes {
        match probe() {
            Ok(source) => return Ok(source),
            Err(e) => reasons.push(format!("{name}: {e}")),
        }
    }
    Err(reasons.join("; "))
}

const WAYLAND: &str = "ext-idle-notify-v1";
const X11: &str = "XScreenSaver";

fn source_order(wayland: bool, threshold: Duration) -> Vec<Probe> {
    let dbus = |spec: &'static DbusSpec| -> Probe {
        (spec.name, Box::new(move || boxed(DbusIdle::open(spec))))
    };
    let first: Probe = if wayland {
        (
            WAYLAND,
            Box::new(move || boxed(WaylandIdle::open(threshold))),
        )
    } else {
        (X11, Box::new(|| boxed(X11Idle::open())))
    };
    vec![first, dbus(&MUTTER), dbus(&SCREENSAVER)]
}

fn boxed<T: IdleSource + 'static>(r: Result<T, String>) -> Result<Source, String> {
    r.map(|s| Box::new(s) as Source)
}

// ---- X11 ----

struct X11Idle {
    conn: x11rb::rust_connection::RustConnection,
    root: u32,
}

impl X11Idle {
    fn open() -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
        let root = conn.setup().roots[screen].root;
        let mut idle = Self { conn, root };
        idle.idle_time()?;
        Ok(idle)
    }
}

impl IdleSource for X11Idle {
    fn idle_time(&mut self) -> Result<Duration, String> {
        let reply = self
            .conn
            .screensaver_query_info(self.root)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        Ok(x11_idle(reply.ms_since_user_input))
    }

    fn name(&self) -> &'static str {
        X11
    }
}

/// `ms_since_user_input` of an `XScreenSaver` `QueryInfo` reply.
fn x11_idle(ms_since_user_input: u32) -> Duration {
    Duration::from_millis(u64::from(ms_since_user_input))
}

// ---- D-Bus pollers ----

/// A session-bus method returning idle time; service and interface share a name.
struct DbusSpec {
    name: &'static str,
    service: &'static str,
    path: &'static str,
    method: &'static str,
    unit: Unit,
}

const MUTTER: DbusSpec = DbusSpec {
    name: "Mutter IdleMonitor",
    service: "org.gnome.Mutter.IdleMonitor",
    path: "/org/gnome/Mutter/IdleMonitor/Core",
    method: "GetIdletime",
    unit: Unit::Millis,
};

const SCREENSAVER: DbusSpec = DbusSpec {
    name: "org.freedesktop.ScreenSaver",
    service: "org.freedesktop.ScreenSaver",
    path: "/org/freedesktop/ScreenSaver",
    method: "GetSessionIdleTime",
    unit: Unit::Seconds,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    /// `u64` milliseconds (Mutter).
    Millis,
    /// `u32` seconds (freedesktop `ScreenSaver`).
    Seconds,
}

struct DbusIdle {
    conn: zbus::blocking::Connection,
    spec: &'static DbusSpec,
}

impl DbusIdle {
    fn open(spec: &'static DbusSpec) -> Result<Self, String> {
        let conn = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
        let mut idle = Self { conn, spec };
        idle.idle_time()?;
        Ok(idle)
    }
}

/// A D-Bus idle-time reply in `unit`.
fn dbus_idle(unit: Unit, reply: &zbus::Message) -> Result<Duration, String> {
    let body = reply.body();
    Ok(match unit {
        Unit::Millis => {
            Duration::from_millis(body.deserialize::<u64>().map_err(|e| e.to_string())?)
        }
        Unit::Seconds => Duration::from_secs(u64::from(
            body.deserialize::<u32>().map_err(|e| e.to_string())?,
        )),
    })
}

impl IdleSource for DbusIdle {
    fn idle_time(&mut self) -> Result<Duration, String> {
        let spec = self.spec;
        let reply = self
            .conn
            .call_method(
                Some(spec.service),
                spec.path,
                Some(spec.service),
                spec.method,
                &(),
            )
            .map_err(|e| e.to_string())?;
        dbus_idle(spec.unit, &reply)
    }

    fn name(&self) -> &'static str {
        self.spec.name
    }
}

// ---- Wayland ext-idle-notify-v1 ----

/// The compositor reports idle only after `threshold`; idle time before that
/// reads as zero, which is all the idle machine needs. Events arrive on a
/// thread, which stops when this is dropped.
struct WaylandIdle {
    threshold: Duration,
    /// When the compositor said "idled"; `None` while active.
    idled: Arc<Mutex<Option<Instant>>>,
    stop: Arc<AtomicBool>,
    notification: ext_idle_notification_v1::ExtIdleNotificationV1,
    qh: QueueHandle<WaylandState>,
    conn: Connection,
}

/// Idle time at `now` for a notification that fired at `idled` after
/// `threshold` of inactivity: the input stopped `threshold` before it fired.
fn wayland_idle_time(idled: Option<Instant>, now: Instant, threshold: Duration) -> Duration {
    idled.map_or(Duration::ZERO, |at| {
        now.saturating_duration_since(at) + threshold
    })
}

struct WaylandState {
    idled: Arc<Mutex<Option<Instant>>>,
}

impl WaylandIdle {
    fn open(threshold: Duration) -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
        let (globals, mut queue) =
            registry_queue_init::<WaylandState>(&conn).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
        let notifier: ext_idle_notifier_v1::ExtIdleNotifierV1 = globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| "the compositor lacks ext-idle-notify-v1".to_owned())?;
        let timeout = u32::try_from(threshold.as_millis()).unwrap_or(u32::MAX);
        let notification = notifier.get_idle_notification(timeout, &seat, &qh, ());
        let idled = Arc::new(Mutex::new(None));
        let mut state = WaylandState {
            idled: idled.clone(),
        };
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("wayland-idle".into())
            .spawn(move || {
                while !stopped.load(Ordering::Relaxed) {
                    if let Err(e) = queue.blocking_dispatch(&mut state) {
                        tracing::warn!(error = %e, "Wayland idle notifications stopped");
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            threshold,
            idled,
            stop,
            notification,
            qh,
            conn,
        })
    }
}

impl Drop for WaylandIdle {
    /// Ends the notification and wakes the thread (a sync reply) so it exits.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.notification.destroy();
        self.conn.display().sync(&self.qh, ());
        let _ = self.conn.flush();
    }
}

impl IdleSource for WaylandIdle {
    fn idle_time(&mut self) -> Result<Duration, String> {
        let idled = *self.idled.lock().unwrap();
        Ok(wayland_idle_time(idled, Instant::now(), self.threshold))
    }

    fn name(&self) -> &'static str {
        WAYLAND
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WaylandState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(WaylandState: ignore wl_seat::WlSeat);
delegate_noop!(WaylandState: ignore wl_callback::WlCallback);
delegate_noop!(WaylandState: ext_idle_notifier_v1::ExtIdleNotifierV1);

impl Dispatch<ext_idle_notification_v1::ExtIdleNotificationV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _: &ext_idle_notification_v1::ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut idled = state.idled.lock().unwrap();
        match event {
            ext_idle_notification_v1::Event::Idled => *idled = Some(Instant::now()),
            ext_idle_notification_v1::Event::Resumed => *idled = None,
            _ => {}
        }
    }
}

// ---- logind: sleep and lock ----

const LOGIN1: &str = "org.freedesktop.login1";
const LOGIN1_PATH: &str = "/org/freedesktop/login1";
const SESSION_INTERFACE: &str = "org.freedesktop.login1.Session";

/// A logind signal → event: `Manager.PrepareForSleep(bool)`, and for our
/// `session` (all sessions if unknown) `Lock`, `Unlock` and `LockedHint`
/// changes.
fn event_for(message: &zbus::Message, session: Option<&str>) -> Option<SessionEvent> {
    let header = message.header();
    let member = header.member()?.as_str();
    let body = message.body();
    if member == "PrepareForSleep" {
        return Some(if body.deserialize::<bool>().ok()? {
            SessionEvent::Sleep
        } else {
            SessionEvent::Wake
        });
    }
    let path = header.path()?.as_str();
    if session.is_some_and(|s| s != path) {
        return None;
    }
    match member {
        "Lock" => Some(SessionEvent::Lock),
        "Unlock" => Some(SessionEvent::Unlock),
        "PropertiesChanged" => {
            let (interface, changed, _): (
                String,
                std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
                Vec<String>,
            ) = body.deserialize().ok()?;
            if interface != SESSION_INTERFACE {
                return None;
            }
            let locked: bool = changed.get("LockedHint")?.try_into().ok()?;
            Some(if locked {
                SessionEvent::Lock
            } else {
                SessionEvent::Unlock
            })
        }
        _ => None,
    }
}

/// This process's logind session object, if it runs in one.
fn own_session(conn: &zbus::blocking::Connection) -> Option<String> {
    let reply = conn
        .call_method(
            Some(LOGIN1),
            LOGIN1_PATH,
            Some("org.freedesktop.login1.Manager"),
            "GetSessionByPID",
            &(std::process::id(),),
        )
        .ok()?;
    let path: zbus::zvariant::OwnedObjectPath = reply.body().deserialize().ok()?;
    Some(path.as_str().to_owned())
}

/// Listens on the system bus on its own thread; ends with the process.
pub(super) fn watch_session(
    on_event: impl Fn(SessionEvent) + Send + Sync + 'static,
) -> Result<Box<dyn std::any::Any>, String> {
    let conn = zbus::blocking::Connection::system().map_err(|e| e.to_string())?;
    let session = own_session(&conn);
    if session.is_none() {
        tracing::warn!("logind session not found; lock events of any session count");
    }
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(LOGIN1)
        .map_err(|e| e.to_string())?
        .build();
    let messages = zbus::blocking::MessageIterator::for_match_rule(rule, &conn, Some(64))
        .map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("logind-events".into())
        .spawn(move || {
            for message in messages.flatten() {
                if let Some(event) = event_for(&message, session.as_deref()) {
                    on_event(event);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Box::new(conn))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use zbus::zvariant::Value;

    use super::*;

    const OURS: &str = "/org/freedesktop/login1/session/_32";
    const OTHER: &str = "/org/freedesktop/login1/session/c1";

    fn signal(
        path: &'static str,
        interface: &'static str,
        member: &'static str,
    ) -> zbus::message::Builder<'static> {
        zbus::Message::signal(path, interface, member).unwrap()
    }

    #[test]
    fn logind_signals_map_to_events() {
        let manager = "org.freedesktop.login1.Manager";
        let ours = Some(OURS);
        let sleep = |on: bool| {
            signal(LOGIN1_PATH, manager, "PrepareForSleep")
                .build(&(on,))
                .unwrap()
        };
        assert_eq!(event_for(&sleep(true), ours), Some(SessionEvent::Sleep));
        assert_eq!(event_for(&sleep(false), ours), Some(SessionEvent::Wake));
        let lock = |path| signal(path, SESSION_INTERFACE, "Lock").build(&()).unwrap();
        let unlock = signal(OURS, SESSION_INTERFACE, "Unlock")
            .build(&())
            .unwrap();
        assert_eq!(event_for(&lock(OURS), ours), Some(SessionEvent::Lock));
        assert_eq!(event_for(&unlock, ours), Some(SessionEvent::Unlock));
        assert_eq!(
            event_for(&lock(OTHER), ours),
            None,
            "another user's session"
        );
        assert_eq!(
            event_for(&lock(OTHER), None),
            Some(SessionEvent::Lock),
            "own session unknown"
        );
        let hint = |locked: bool| {
            let changed: HashMap<&str, Value<'_>> =
                HashMap::from([("LockedHint", Value::from(locked))]);
            signal(OURS, "org.freedesktop.DBus.Properties", "PropertiesChanged")
                .build(&(SESSION_INTERFACE, changed, Vec::<&str>::new()))
                .unwrap()
        };
        assert_eq!(event_for(&hint(true), ours), Some(SessionEvent::Lock));
        assert_eq!(event_for(&hint(false), ours), Some(SessionEvent::Unlock));
        let new = signal(LOGIN1_PATH, manager, "SessionNew")
            .build(&("1", "/s/1"))
            .unwrap();
        assert_eq!(event_for(&new, ours), None);
    }

    struct Fake(&'static str);

    impl IdleSource for Fake {
        fn idle_time(&mut self) -> Result<Duration, String> {
            Ok(Duration::ZERO)
        }

        fn name(&self) -> &'static str {
            self.0
        }
    }

    fn probe(name: &'static str, ok: bool) -> Probe {
        (
            name,
            Box::new(move || {
                if ok {
                    Ok(Box::new(Fake(name)) as Source)
                } else {
                    Err("absent".into())
                }
            }),
        )
    }

    #[test]
    fn fallback_chain_takes_the_first_working_source() {
        let chosen = first_available(vec![probe("a", false), probe("b", true), probe("c", true)]);
        assert_eq!(chosen.map(|s| s.name()), Ok("b"));
        let none = first_available(vec![probe("a", false), probe("b", false)]);
        assert_eq!(none.err(), Some("a: absent; b: absent".to_owned()));
    }

    #[test]
    fn wayland_idle_is_back_dated_by_the_threshold() {
        let now = Instant::now();
        let threshold = Duration::from_secs(300);
        assert_eq!(wayland_idle_time(None, now, threshold), Duration::ZERO);
        let fired = now.checked_sub(Duration::from_secs(20)).unwrap();
        assert_eq!(
            wayland_idle_time(Some(fired), now, threshold),
            Duration::from_secs(320)
        );
    }

    #[test]
    fn dbus_replies_in_their_units() {
        let reply = |body: &dyn Fn(zbus::message::Builder<'_>) -> zbus::Message| {
            body(zbus::Message::method_call("/p", "M").unwrap())
        };
        let millis = reply(&|b| b.build(&(1500u64,)).unwrap());
        assert_eq!(
            dbus_idle(Unit::Millis, &millis),
            Ok(Duration::from_millis(1500))
        );
        let secs = reply(&|b| b.build(&(42u32,)).unwrap());
        assert_eq!(dbus_idle(Unit::Seconds, &secs), Ok(Duration::from_secs(42)));
        assert!(dbus_idle(Unit::Seconds, &millis).is_err());
    }

    #[test]
    fn source_order_per_session_type() {
        let names = |wayland| {
            source_order(wayland, Duration::from_secs(300))
                .into_iter()
                .map(|(name, _)| name)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(true),
            [
                "ext-idle-notify-v1",
                "Mutter IdleMonitor",
                "org.freedesktop.ScreenSaver"
            ]
        );
        assert_eq!(
            names(false),
            [
                "XScreenSaver",
                "Mutter IdleMonitor",
                "org.freedesktop.ScreenSaver"
            ]
        );
    }

    #[test]
    fn x11_milliseconds_become_idle_time() {
        assert_eq!(x11_idle(90_000), Duration::from_secs(90));
        assert_eq!(
            x11_idle(u32::MAX),
            Duration::from_millis(u64::from(u32::MAX))
        );
    }
}
