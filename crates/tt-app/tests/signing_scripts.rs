//! The bash helpers for signing and checking installers, with recorded output of
//! the systems' tools.
#![cfg(unix)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Runs `script` with the signing helpers loaded and only `vars` and `PATH` set.
fn bash(script: &str, args: &[&str], vars: &[(&str, &str)], stdin: &str) -> Output {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/lib");
    let script = format!(
        "set -euo pipefail; for f in signing macos-signing; do . \"$0/$f.sh\"; done; {script}"
    );
    let mut child = Command::new("bash")
        .args(["-c", &script])
        .arg(lib)
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(vars.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A helper that stops reading early closes the pipe.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

fn stdout(out: &Output) -> &str {
    std::str::from_utf8(&out.stdout).unwrap().trim_end()
}

fn stderr(out: &Output) -> &str {
    std::str::from_utf8(&out.stderr).unwrap().trim_end()
}

#[test]
fn a_final_release_needs_every_variable() {
    let require = "signing_require CERT TEAM KEY";
    let all = [("CERT", "s3cret"), ("TEAM", "ABCDE12345"), ("KEY", "k3y")];
    assert!(bash(require, &[], &all, "").status.success());

    let out = bash(require, &[], &[("CERT", "s3cret"), ("KEY", "")], "");
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("not set: TEAM KEY "),
        "{}",
        stderr(&out)
    );
    assert!(!stderr(&out).contains("s3cret"));
}

#[test]
fn other_builds_are_signed_only_with_every_variable() {
    let complete = "signing_complete CERT TEAM";
    let out = bash(complete, &[], &[("CERT", "s3cret"), ("TEAM", "x")], "");
    assert!(out.status.success());
    assert_eq!(stderr(&out), "");

    let out = bash(complete, &[], &[], "");
    assert!(!out.status.success());
    assert_eq!(stderr(&out), "", "unsigned on purpose");

    let out = bash(complete, &[], &[("CERT", "s3cret")], "");
    assert!(!out.status.success());
    assert_eq!(
        stderr(&out),
        "warning: signing variables missing: TEAM",
        "a typo"
    );
}

#[test]
fn the_file_name_says_whether_it_is_signed() {
    let expected = |name: &str, require: &str| {
        let out = bash("signing_expected \"$1\" \"$2\"", &[name, require], &[], "");
        out.status.success().then(|| stdout(&out).to_owned())
    };
    let (signed, unsigned) = ("app_1.0_arm64.dmg", "app_1.0_arm64-unsigned.dmg");
    assert_eq!(expected(signed, "0").as_deref(), Some("1"));
    assert_eq!(expected(signed, "1").as_deref(), Some("1"));
    assert_eq!(expected(unsigned, "0").as_deref(), Some("0"));
    assert_eq!(expected(unsigned, "1"), None);
}

#[test]
fn the_identity_of_the_team_is_used() {
    let identity = |list: &str| {
        let out = bash("macos_identity \"$1\"", &["ABCDE12345"], &[], list);
        assert!(out.status.success());
        stdout(&out).to_owned()
    };
    let expired =
        "  1) 1111 \"Developer ID Application: Example (ABCDE12345)\" (CSSMERR_TP_CERT_EXPIRED)\n";
    let others = "  2) 2222 \"Apple Development: Example (ABCDE12345)\"\n  \
                  3) 3333 \"Developer ID Application: Other (ZZZZZ99999)\"\n";
    let valid = "  4) 4444 \"Developer ID Application: Example (ABCDE12345)\"\n";
    let list = |matching: &str, valid: &str| {
        format!(
            "\nPolicy: Code Signing\n  Matching identities\n{matching}     4 identities found\n\n  \
             Valid identities only\n{valid}     3 valid identities found\n"
        )
    };
    assert_eq!(
        identity(&list(
            &format!("{expired}{others}{valid}"),
            &format!("{others}{valid}")
        )),
        "4444"
    );
    // Found as well, so that its expiry is reported.
    assert_eq!(
        identity(&list(&format!("{expired}{others}"), others)),
        "1111"
    );
    assert_eq!(identity(&list(others, others)), "");
}

#[test]
fn the_certificate_of_the_identity_is_picked() {
    let certificate = |sha1: &str, body: &str| {
        format!(
            "SHA-256 hash: FF\nSHA-1 hash: {sha1}\n-----BEGIN CERTIFICATE-----\n{body}\n-----END CERTIFICATE-----\n"
        )
    };
    let list =
        certificate("AA", "first") + &certificate("BB", "second") + &certificate("CC", "third");
    let out = bash("macos_certificate \"$1\"", &["BB"], &[], &list);
    assert_eq!(
        stdout(&out),
        "-----BEGIN CERTIFICATE-----\nsecond\n-----END CERTIFICATE-----"
    );
}

/// Valid in 2020 only; its key was thrown away.
const EXPIRED: &str = "-----BEGIN CERTIFICATE-----
MIIBeDCCAR+gAwIBAgIULMP1vUPh62LvDi+zQ3IQWXplo3kwCgYIKoZIzj0EAwIw
EjEQMA4GA1UEAwwHRXhwaXJlZDAeFw0yMDAxMDEwMDAwMDBaFw0yMTAxMDEwMDAw
MDBaMBIxEDAOBgNVBAMMB0V4cGlyZWQwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNC
AATH9clRwgqgjgrnR4WuY97zXk7Wu9YHsUAXlEzTfZ/o4NUXUNQtXYLn4Ksihapi
fSwLJFRzrOQfdrDaf2eWhAC8o1MwUTAdBgNVHQ4EFgQUvGmGBMtLkACTurNN9LjF
CjQqhsUwHwYDVR0jBBgwFoAUvGmGBMtLkACTurNN9LjFCjQqhsUwDwYDVR0TAQH/
BAUwAwEB/zAKBggqhkjOPQQDAgNHADBEAiBDqqoo/dProWLgsULTgYCaCsVvLLL6
txFiNbHtnHIcyAIgHMWigkRY+HUDf6hdOn5s+JIzxL67ZViotKNhBfXfZmc=
-----END CERTIFICATE-----
";

#[test]
fn the_certificate_expiry_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| -> PathBuf { dir.path().join(name) };
    let status = |pem: &Path| {
        let pem = pem.to_str().unwrap();
        bash("macos_cert_expiry_status \"$1\"", &[pem], &[], "")
    };
    for (days, expected) in [("59", "warn"), ("61", "ok")] {
        let pem = path(days);
        let made = Command::new("openssl")
            .args(["req", "-x509", "-newkey", "ec", "-pkeyopt"])
            .args(["ec_paramgen_curve:prime256v1", "-nodes", "-subj"])
            .args(["/CN=Test", "-days", days, "-keyout"])
            .arg(path("key"))
            .arg("-out")
            .arg(&pem)
            .output()
            .unwrap();
        assert!(made.status.success(), "{}", stderr(&made));
        assert_eq!(stdout(&status(&pem)), expected, "{days} days");
    }
    let pem = path("expired");
    std::fs::write(&pem, EXPIRED).unwrap();
    assert_eq!(stdout(&status(&pem)), "expired");

    std::fs::write(&pem, "").unwrap();
    assert!(!status(&pem).status.success(), "not a certificate");
}

const SIGNED: &str = "Executable=/mount/Example.app/Contents/MacOS/example
Identifier=com.example.app
Format=app bundle with Mach-O thin (arm64)
CodeDirectory v=20500 size=28060 flags=0x10000(runtime) hashes=870+3 location=embedded
CDHash=aefb0507e3a535a89bcc8e439ab6ee2286c3b7d5
Signature size=9041
Authority=Developer ID Application: Example (ABCDE12345)
Authority=Developer ID Certification Authority
Authority=Apple Root CA
Timestamp=1 Jan 2027 at 02:43:28
Info.plist entries=14
TeamIdentifier=ABCDE12345
Runtime Version=26.5.0
Sealed Resources version=2 rules=13 files=1
Internal requirements count=1 size=176
";

const ADHOC: &str = "Executable=/mount/Example.app/Contents/MacOS/example
Identifier=com.example.app
Format=app bundle with Mach-O thin (arm64)
CodeDirectory v=20400 size=28043 flags=0x2(adhoc) hashes=870+2 location=embedded
CDHash=e2391da56ab7016cf1a16242854b8b9872d44c1d
Signature=adhoc
Info.plist entries=14
TeamIdentifier=not set
Sealed Resources version=2 rules=13 files=1
Internal requirements count=0 size=12
";

fn problems(info: &str) -> Vec<String> {
    let out = bash(
        "macos_signature_problems \"$1\"",
        &["ABCDE12345"],
        &[],
        info,
    );
    assert!(out.status.success(), "{}", stderr(&out));
    stdout(&out).lines().map(str::to_owned).collect()
}

#[test]
fn a_release_signature_is_complete() {
    assert_eq!(problems(SIGNED), Vec::<String>::new());
    for (from, to, problem) in [
        (
            "TeamIdentifier=ABCDE12345",
            "TeamIdentifier=ZZZZZ99999",
            "Team ID is 'ZZZZZ99999', expected 'ABCDE12345'",
        ),
        ("Timestamp=", "Signed Time=", "no secure timestamp"),
        ("0x10000(runtime)", "0x0(none)", "no hardened runtime"),
        (
            "Developer ID Application",
            "Apple Development",
            "no Developer ID Application signature",
        ),
    ] {
        assert_eq!(problems(&SIGNED.replace(from, to)), [problem]);
    }
    assert_eq!(problems(ADHOC).len(), 4);
}

#[test]
fn an_ad_hoc_signature_is_recognized() {
    assert!(bash("macos_is_adhoc", &[], &[], ADHOC).status.success());
    assert!(!bash("macos_is_adhoc", &[], &[], SIGNED).status.success());
}

#[test]
fn only_a_notarized_developer_id_passes_gatekeeper() {
    let notarized = |info: &str| bash("macos_is_notarized", &[], &[], info).status.success();
    let origin = "origin=Developer ID Application: Example (ABCDE12345)\n";
    for (verdict, expected) in [
        ("accepted\nsource=Notarized Developer ID\n", true),
        ("rejected\nsource=Unnotarized Developer ID\n", false),
        // Gatekeeper is turned off.
        ("accepted\nsource=Unnotarized Developer ID\n", false),
        ("accepted\noverride=security disabled\n", false),
        ("rejected\nsource=Notarized Developer ID\n", false),
    ] {
        let info = format!("/mount/Example.app: {verdict}{origin}");
        assert_eq!(notarized(&info), expected, "{info}");
    }
}
