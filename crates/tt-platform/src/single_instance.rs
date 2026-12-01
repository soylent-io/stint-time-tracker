//! One instance per user session, via a local socket (Unix domain socket / Windows named pipe).
//!
//! The first instance listens. A later instance connects, sends `activate` and exits.
//! The socket also accepts `close-window` (used by `cargo xtask footprint`).
//! Each request is answered with `ok`, or `quitting` once the instance is shutting
//! down; a new launch then waits until it can become the first instance itself.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use interprocess::local_socket::{Listener, ListenerOptions, Name, Stream, prelude::*};

/// A request sent to the running instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Show and focus the main window.
    Activate,
    /// Close the main window, keep running.
    CloseWindow,
}

impl Request {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Activate => "activate",
            Self::CloseWindow => "close-window",
        }
    }

    fn parse(line: &str) -> Option<Self> {
        [Self::Activate, Self::CloseWindow]
            .into_iter()
            .find(|r| r.as_str() == line.trim_end())
    }
}

const REPLY_QUITTING: &str = "quitting";
/// How long a new launch retries a busy or transient connect error.
const BUSY_PATIENCE: Duration = Duration::from_secs(1);
/// How long a new launch waits for a quitting instance to exit.
const QUIT_PATIENCE: Duration = Duration::from_secs(10);
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);

/// Answer of the running instance to [`send`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Accepted,
    /// The instance is shutting down and ignored the request.
    Quitting,
}

/// Marks the serving instance as quitting (see [`InstanceHandle::release`]).
#[derive(Debug, Clone, Default)]
pub struct InstanceHandle(Arc<AtomicBool>);

impl InstanceHandle {
    /// From now on, requests are answered with `quitting` and not delivered.
    pub fn release(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_released(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Where the instance socket lives.
#[derive(Debug, Clone)]
pub struct InstanceKey {
    #[cfg(unix)]
    path: std::path::PathBuf,
    #[cfg(windows)]
    pipe: String,
}

impl InstanceKey {
    /// Per-user key. Linux: `$XDG_RUNTIME_DIR/<app_id>.sock`, else
    /// `<private_dir>/instance.sock`. macOS: always `<private_dir>/instance.sock`
    /// (`$TMPDIR` differs between Finder and login-item launches). Windows: a
    /// named pipe per user SID (else user name, else private dir).
    pub fn for_app(app_id: &str, private_dir: &Path) -> Self {
        #[cfg(unix)]
        {
            let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
                .filter(|d| !d.is_empty() && cfg!(not(target_os = "macos")));
            let path = match runtime_dir {
                Some(dir) => Path::new(&dir).join(format!("{app_id}.sock")),
                None => private_dir.join("instance.sock"),
            };
            Self { path }
        }
        #[cfg(windows)]
        {
            let user = crate::windows::process_user_sid(None)
                .or_else(|_| std::env::var("USERNAME"))
                .ok()
                .filter(|u| !u.is_empty());
            match user {
                Some(user) => Self {
                    pipe: format!("{app_id}-{user}.sock"),
                },
                // Never a name shared by all users without one.
                None => Self::in_profile(app_id, private_dir),
            }
        }
    }

    /// Key private to a profile directory (tests, footprint runs).
    pub fn in_profile(app_id: &str, dir: &Path) -> Self {
        #[cfg(unix)]
        {
            let _ = app_id;
            Self {
                path: dir.join("instance.sock"),
            }
        }
        #[cfg(windows)]
        {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::hash::DefaultHasher::new();
            dir.hash(&mut hasher);
            Self {
                pipe: format!("{app_id}-{:016x}.sock", hasher.finish()),
            }
        }
    }

    /// Exclusive lock on `<socket>.lock`, released on drop or process exit.
    /// Best effort: without it, launches only race as before.
    #[cfg(unix)]
    fn lock(&self) -> Option<std::fs::File> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.path.with_extension("lock"))
            .and_then(|file| file.lock().map(|()| file));
        file.inspect_err(|e| tracing::warn!(error = %e, "single-instance lock unavailable"))
            .ok()
    }

    fn name(&self) -> io::Result<Name<'_>> {
        #[cfg(unix)]
        {
            use interprocess::local_socket::GenericFilePath;
            self.path.as_path().to_fs_name::<GenericFilePath>()
        }
        #[cfg(windows)]
        {
            use interprocess::local_socket::GenericNamespaced;
            self.pipe.as_str().to_ns_name::<GenericNamespaced>()
        }
    }
}

/// Outcome of [`acquire`].
#[derive(Debug)]
pub enum Instance {
    /// This process is the first instance.
    Primary(PrimaryInstance),
    /// Another instance is running and was asked to activate.
    Secondary,
}

/// Owns the listening socket of the first instance.
#[derive(Debug)]
pub struct PrimaryInstance {
    listener: Listener,
}

impl PrimaryInstance {
    /// Accepts connections on a background thread and calls `on_request` for each
    /// request. Each connection is read on its own thread, so a silent client
    /// cannot block later requests.
    pub fn serve(
        self,
        on_request: impl Fn(Request) + Send + Sync + 'static,
    ) -> io::Result<InstanceHandle> {
        let handle = InstanceHandle::default();
        let released = handle.clone();
        let on_request = Arc::new(on_request);
        std::thread::Builder::new()
            .name("single-instance".into())
            .spawn(move || {
                for conn in self.listener.incoming() {
                    let conn = match conn {
                        Ok(conn) => conn,
                        Err(e) => {
                            tracing::warn!(error = %e, "single-instance accept failed");
                            continue;
                        }
                    };
                    let on_request = Arc::clone(&on_request);
                    let released = released.clone();
                    let reader = std::thread::Builder::new()
                        .name("single-instance-conn".into())
                        .spawn(move || handle_connection(conn, &released, &*on_request));
                    if let Err(e) = reader {
                        tracing::warn!(error = %e, "single-instance reader failed");
                    }
                }
            })?;
        Ok(handle)
    }
}

/// Recv timeouts are unsupported on Windows named pipes; there reads just wait.
fn set_timeout(conn: &Stream, timeout: Duration) {
    let _ = interprocess::local_socket::traits::Stream::set_recv_timeout(conn, Some(timeout));
}

fn read_line(reader: &mut BufReader<Stream>) -> Option<String> {
    let mut line = String::new();
    reader.take(64).read_line(&mut line).ok()?;
    Some(line)
}

fn handle_connection(conn: Stream, released: &InstanceHandle, on_request: &dyn Fn(Request)) {
    set_timeout(&conn, Duration::from_secs(5));
    let mut reader = BufReader::new(conn);
    let Some(request) = read_line(&mut reader).as_deref().and_then(Request::parse) else {
        tracing::debug!("ignored single-instance connection");
        return;
    };
    // Deliver before replying: once a sender has its answer, its request is
    // queued, so requests from one sender arrive in order.
    let quitting = released.is_released();
    if !quitting {
        on_request(request);
    }
    let reply = if quitting { REPLY_QUITTING } else { "ok" };
    let _ = reader.get_mut().write_all(format!("{reply}\n").as_bytes());
}

/// Sends `request` to the running instance. Fails if none is listening, or with
/// `PermissionDenied` if the socket belongs to another user.
pub fn send(key: &InstanceKey, request: Request) -> io::Result<Reply> {
    let mut conn = Stream::connect(key.name()?)?;
    #[cfg(windows)]
    check_same_user(&conn)?;
    conn.write_all(format!("{}\n", request.as_str()).as_bytes())?;
    conn.flush()?;
    set_timeout(&conn, REPLY_TIMEOUT);
    // No answer (older instance, timeout) counts as accepted.
    let reply = read_line(&mut BufReader::new(conn)).unwrap_or_default();
    Ok(if reply.trim_end() == REPLY_QUITTING {
        Reply::Quitting
    } else {
        Reply::Accepted
    })
}

/// Becomes the first instance, or activates the running one.
///
/// A socket left behind by a crashed instance is detected (nobody accepts) and replaced.
pub fn acquire(key: &InstanceKey) -> io::Result<Instance> {
    // Unix: launches take turns, so one cannot replace another's fresh socket.
    #[cfg(unix)]
    let _lock = key.lock();
    let start = Instant::now();
    loop {
        match send(key, Request::Activate) {
            Ok(Reply::Accepted) => return Ok(Instance::Secondary),
            Ok(Reply::Quitting) if start.elapsed() > QUIT_PATIENCE => {
                return Err(io::Error::other("running instance did not finish quitting"));
            }
            Err(e) if is_absent(&e) => match listen(key) {
                Ok(listener) => return Ok(Instance::Primary(PrimaryInstance { listener })),
                // Windows: a concurrent launch created the pipe first; activate it.
                Err(e)
                    if cfg!(windows)
                        && e.kind() == io::ErrorKind::PermissionDenied
                        && start.elapsed() <= BUSY_PATIENCE => {}
                Err(e) => return Err(e),
            },
            // Another user's pipe or socket: retrying cannot help.
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err(e),
            // Busy (e.g. all pipe instances in use) or transient.
            Err(e) if start.elapsed() > BUSY_PATIENCE => return Err(e),
            Ok(Reply::Quitting) | Err(_) => {}
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Nobody listens: replace a stale socket file, never a live listener's.
fn listen(key: &InstanceKey) -> io::Result<Listener> {
    let options = ListenerOptions::new().name(key.name()?).try_overwrite(true);
    #[cfg(windows)]
    let options = match user_only_descriptor() {
        Ok(sd) => {
            use interprocess::os::windows::local_socket::ListenerOptionsExt;
            options.security_descriptor(sd)
        }
        Err(e) => {
            tracing::warn!(error = %e, "instance pipe keeps the default access list");
            options
        }
    };
    options.create_sync()
}

/// Pipe access for this user only (elevated or not) and SYSTEM. The default
/// list of an elevated instance would shut out the user's normal launches.
#[cfg(windows)]
fn user_only_descriptor()
-> io::Result<interprocess::os::windows::security_descriptor::SecurityDescriptor> {
    let sid = crate::windows::process_user_sid(None)?;
    let sddl = widestring::U16CString::from_str(format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)"))
        .map_err(io::Error::other)?;
    interprocess::os::windows::security_descriptor::SecurityDescriptor::deserialize(&sddl)
}

/// Named pipes live in one machine-wide namespace, so another user could create
/// ours first. Refuse to talk to a pipe whose server runs as someone else.
#[cfg(windows)]
fn check_same_user(conn: &Stream) -> io::Result<()> {
    use crate::windows::{process_session_id, process_user_sid};

    let server = conn
        .peer_creds()?
        .pid()
        .ok_or_else(|| io::Error::other("instance pipe server has no process id"))?;
    let same = match process_user_sid(Some(server)) {
        Ok(sid) => sid == process_user_sid(None)?,
        // An elevated instance's token is unreadable from a normal launch; other
        // users' processes run in other sessions.
        Err(_) => process_session_id(server)? == process_session_id(std::process::id())?,
    };
    if same {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "instance pipe belongs to another user",
        ))
    }
}

/// No socket, or a socket nobody accepts on (left behind by a crash).
fn is_absent(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn second_acquire_activates_first() {
        let dir = tempfile::tempdir().unwrap();
        let key = InstanceKey::in_profile("tt-test", dir.path());
        let Instance::Primary(primary) = acquire(&key).unwrap() else {
            panic!("first acquire must be primary");
        };
        let (tx, rx) = mpsc::channel();
        primary.serve(move |r| tx.send(r).unwrap()).unwrap();

        assert!(matches!(acquire(&key).unwrap(), Instance::Secondary));
        assert_eq!(send(&key, Request::CloseWindow).unwrap(), Reply::Accepted);
        let timeout = Duration::from_secs(5);
        assert_eq!(rx.recv_timeout(timeout).unwrap(), Request::Activate);
        assert_eq!(rx.recv_timeout(timeout).unwrap(), Request::CloseWindow);
    }

    #[test]
    fn quitting_instance_turns_requests_away() {
        let dir = tempfile::tempdir().unwrap();
        let key = InstanceKey::in_profile("tt-test", dir.path());
        let Instance::Primary(primary) = acquire(&key).unwrap() else {
            panic!("first acquire must be primary");
        };
        let (tx, rx) = mpsc::channel();
        let handle = primary.serve(move |r| tx.send(r).unwrap()).unwrap();

        handle.release();
        assert_eq!(send(&key, Request::Activate).unwrap(), Reply::Quitting);
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn silent_client_does_not_block_activation() {
        let dir = tempfile::tempdir().unwrap();
        let key = InstanceKey::in_profile("tt-test", dir.path());
        let Instance::Primary(primary) = acquire(&key).unwrap() else {
            panic!("first acquire must be primary");
        };
        let (tx, rx) = mpsc::channel();
        primary.serve(move |r| tx.send(r).unwrap()).unwrap();

        let _silent = Stream::connect(key.name().unwrap()).unwrap();
        send(&key, Request::Activate).unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Ok(Request::Activate)
        );
    }

    #[cfg(unix)]
    #[test]
    fn app_key_is_private_unless_runtime_dir() {
        let dir = tempfile::tempdir().unwrap();
        let key = InstanceKey::for_app("tt-test", dir.path());
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|d| !d.is_empty() && cfg!(not(target_os = "macos")));
        let expected = match runtime_dir {
            Some(runtime) => Path::new(&runtime).join("tt-test.sock"),
            None => dir.path().join("instance.sock"),
        };
        assert_eq!(key.path, expected);
    }

    #[cfg(windows)]
    #[test]
    fn user_only_descriptor_parses() {
        user_only_descriptor().unwrap();
    }

    #[test]
    fn send_without_instance_fails() {
        let dir = tempfile::tempdir().unwrap();
        let key = InstanceKey::in_profile("tt-test", dir.path());
        assert!(send(&key, Request::Activate).is_err());
    }

    #[test]
    fn parses_requests() {
        assert_eq!(Request::parse("activate\n"), Some(Request::Activate));
        assert_eq!(Request::parse("close-window"), Some(Request::CloseWindow));
        assert_eq!(Request::parse("quit"), None);
    }

    #[test]
    fn concurrent_launches_yield_one_primary() {
        let dir = tempfile::tempdir().unwrap();
        let key = InstanceKey::in_profile("tt-test", dir.path());
        let barrier = Arc::new(std::sync::Barrier::new(8));
        let launches: Vec<_> = (0..8)
            .map(|_| {
                let (key, barrier) = (key.clone(), Arc::clone(&barrier));
                std::thread::spawn(move || {
                    barrier.wait();
                    match acquire(&key).unwrap() {
                        Instance::Primary(primary) => primary.serve(|_| {}).map(Some).unwrap(),
                        Instance::Secondary => None,
                    }
                })
            })
            .collect();
        let primaries = launches
            .into_iter()
            .filter_map(|t| t.join().unwrap())
            .count();
        assert_eq!(primaries, 1);
    }

    #[cfg(unix)]
    #[test]
    fn stale_socket_does_not_block_startup() {
        let dir = tempfile::tempdir().unwrap();
        // A bound-then-dropped std listener leaves its socket file behind, like a crash.
        let path = dir.path().join("instance.sock");
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        assert!(path.exists());

        let key = InstanceKey::in_profile("tt-test", dir.path());
        assert!(matches!(acquire(&key).unwrap(), Instance::Primary(_)));
    }
}
