//! A second launch activates the running instance and exits with code 0.

use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tt_core::dirs::APP_ID;
use tt_core::launch::{BACKGROUND_ENV, PROFILE_DIR_ENV};
use tt_platform::single_instance::{self, Instance, InstanceKey, Request};

#[test]
fn second_launch_activates_first_and_exits_zero() {
    let profile = tempfile::tempdir().unwrap();
    let key = InstanceKey::in_profile(APP_ID, profile.path());
    let Instance::Primary(primary) = single_instance::acquire(&key).unwrap() else {
        panic!("test instance must be primary");
    };
    let (tx, rx) = mpsc::channel();
    primary
        .serve(move |request| tx.send(request).unwrap())
        .unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_stint"))
        .env(PROFILE_DIR_ENV, profile.path())
        .env(BACKGROUND_ENV, "1")
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            panic!("second instance did not exit; it probably started as primary");
        }
        std::thread::sleep(Duration::from_millis(50));
    };

    assert!(status.success(), "{status}");
    let request = rx.recv_timeout(Duration::from_secs(5));
    assert_eq!(request, Ok(Request::Activate));
}
