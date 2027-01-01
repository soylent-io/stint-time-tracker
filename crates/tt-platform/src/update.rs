//! Installing an update, and how this copy of the app was installed. The
//! steps go through a [`Host`], so they are tested on any OS.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// How the running app was installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    /// The `.app` bundle at this path.
    MacBundle(PathBuf),
    /// The per-user MSI.
    Msi,
    Deb,
    Rpm,
}

impl InstallKind {
    /// The package manager owns the files: the app only points to the release.
    pub fn is_package(&self) -> bool {
        matches!(self, Self::Deb | Self::Rpm)
    }

    /// File extension of the installer.
    pub fn extension(&self) -> &'static str {
        match self {
            Self::MacBundle(_) => "dmg",
            Self::Msi => "msi",
            Self::Deb => "deb",
            Self::Rpm => "rpm",
        }
    }

    /// The installer's name in the update manifest, for a CPU as in
    /// [`std::env::consts::ARCH`].
    pub fn manifest_key(&self, arch: &str) -> String {
        match self {
            Self::MacBundle(_) => format!("darwin-{arch}"),
            Self::Msi => format!("windows-{arch}"),
            Self::Deb | Self::Rpm => format!("linux-{arch}-{}", self.extension()),
        }
    }
}

/// What to start once the app has ended its work, as the last thing it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AfterQuit {
    pub program: String,
    /// On Windows passed on as they are, with their own quotes.
    pub args: Vec<String>,
}

impl AfterQuit {
    /// Starts it without waiting; it outlives this process.
    pub fn spawn(&self) -> io::Result<()> {
        let mut command = Command::new(&self.program);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            for arg in &self.args {
                command.raw_arg(arg);
            }
            command.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(not(windows))]
        command.args(&self.args);
        // launchd, which starts the app at login, ends the app's process group
        // with the app.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        command.spawn().map(drop)
    }
}

/// How an install went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    /// Quit, then start this; it starts the new version.
    Quit(AfterQuit),
    /// macOS: the app cannot replace itself, so the disk image was opened.
    OpenedImage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    Failed(String),
    /// The new app is not signed like this one; for the log.
    Unverified(String),
    /// The new app needs this version of the OS.
    OldSystem(String),
}

/// What installing needs from the OS.
pub trait Host {
    /// Runs a program to its end; its output (stdout and stderr), or why it
    /// failed.
    fn run(&self, program: &str, args: &[&str]) -> Result<String, String>;
    /// New files can be created in this folder.
    fn can_write(&self, folder: &Path) -> bool;
    /// The folder belongs to this user, who can therefore remove it.
    fn owns(&self, folder: &Path) -> bool;
    /// Exchanges two folders in one step.
    fn exchange(&self, a: &Path, b: &Path) -> io::Result<()>;
    /// Removes a folder, if it exists; `false` if some of it is left.
    fn remove(&self, folder: &Path) -> bool;
}

/// This computer.
pub struct ThisComputer;

impl Host for ThisComputer {
    fn run(&self, program: &str, args: &[&str]) -> Result<String, String> {
        let output = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{program}: {e}"))?;
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        if output.status.success() {
            Ok(text)
        } else {
            Err(format!("{program}: {}: {}", output.status, text.trim()))
        }
    }

    fn can_write(&self, folder: &Path) -> bool {
        tempfile::tempfile_in(folder).is_ok()
    }

    #[cfg(target_os = "macos")]
    fn owns(&self, folder: &Path) -> bool {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(folder).is_ok_and(|m| m.uid() == rustix::process::geteuid().as_raw())
    }

    #[cfg(not(target_os = "macos"))]
    fn owns(&self, _: &Path) -> bool {
        false
    }

    #[cfg(target_os = "macos")]
    fn exchange(&self, a: &Path, b: &Path) -> io::Result<()> {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        Ok(renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE)?)
    }

    #[cfg(not(target_os = "macos"))]
    fn exchange(&self, _: &Path, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn remove(&self, folder: &Path) -> bool {
        match std::fs::remove_dir_all(folder) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                tracing::warn!(folder = %folder.display(), error = %e, "not removed");
                false
            }
            _ => true,
        }
    }
}

/// The names the app is installed under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppNames {
    /// The bundle is `<name>.app`.
    pub name: &'static str,
    /// Linux package name.
    pub package: &'static str,
    /// macOS bundle id.
    pub id: &'static str,
}

/// How the running executable was installed; `None` for a development build
/// or a copy made otherwise. Blocking: on Linux it asks the package manager.
pub fn install_kind(names: &AppNames) -> Option<InstallKind> {
    // Canonical on Linux, so that `/bin` (a link) matches the package's path.
    let exe = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        bundle_of(&exe).map(InstallKind::MacBundle)
    } else if cfg!(windows) {
        is_msi(&exe, msi_folder()?.as_ref()).then_some(InstallKind::Msi)
    } else {
        package_of(&ThisComputer, &exe, names.package)
    }
}

/// Linux: a package upgrade replaced the program while it runs.
pub fn is_replaced() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.to_string_lossy().ends_with(DELETED))
}

/// Linux adds it to the path of a running program whose file is gone.
const DELETED: &str = " (deleted)";

/// `<x>.app` of `<x>.app/Contents/MacOS/<exe>`.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let bundle = macos.parent()?.parent()?;
    (macos.ends_with("Contents/MacOS") && bundle.extension()? == "app")
        .then(|| bundle.to_path_buf())
}

/// Names shared with packaging/windows/main.wxs: the key under
/// `HKEY_CURRENT_USER`, its value with the install folder, and the property
/// that starts the new version.
pub const MSI_KEY: &str = r"Software\soylent\Stint";
pub const MSI_FOLDER: &str = "InstallDir";
pub const MSI_RELAUNCH: &str = "RELAUNCH";

/// The folder the MSI installed to.
#[cfg(windows)]
fn msi_folder() -> Option<String> {
    windows_registry::CURRENT_USER
        .open(MSI_KEY)
        .and_then(|key| key.get_string(MSI_FOLDER))
        .ok()
}

#[cfg(not(windows))]
fn msi_folder() -> Option<String> {
    None
}

/// `folder` may end with a separator; Windows paths ignore case.
fn is_msi(exe: &Path, folder: &Path) -> bool {
    let parts = |path: &Path| -> Vec<_> {
        path.components()
            .map(|c| c.as_os_str().to_ascii_lowercase())
            .collect()
    };
    exe.parent().is_some_and(|p| parts(p) == parts(folder))
}

fn package_of(host: &impl Host, exe: &Path, package: &str) -> Option<InstallKind> {
    let exe = exe.to_str()?;
    let exe = exe.strip_suffix(DELETED).unwrap_or(exe);
    // `stint: /usr/bin/stint`; on multiarch `stint:amd64: …`.
    if let Ok(owner) = host.run("dpkg", &["-S", exe])
        && owner.lines().any(|line| {
            line.strip_suffix(exe)
                .and_then(|l| l.split(':').next())
                .is_some_and(|name| name == package)
        })
    {
        return Some(InstallKind::Deb);
    }
    let owner = host.run("rpm", &["-qf", "--queryformat", "%{NAME}", exe]);
    owner
        .is_ok_and(|name| name.trim() == package)
        .then_some(InstallKind::Rpm)
}

/// Where the new bundle is prepared, and the old one is after the exchange.
fn staged(bundle: &Path) -> PathBuf {
    bundle.with_file_name(".stint-update.app")
}

/// Where the disk image in the same folder is mounted.
const MOUNT: &str = "image.mount";

/// Removes what an install left that was cut off by a quit; `downloads` is the
/// installer's folder. Not while an install runs. Blocking.
pub fn clean(host: &impl Host, kind: &InstallKind, downloads: &Path) {
    let InstallKind::MacBundle(bundle) = kind else {
        return;
    };
    let mount = downloads.join(MOUNT);
    if mount.exists() {
        detach(host, &mount);
    }
    host.remove(&staged(bundle));
}

fn detach(host: &impl Host, mount: &Path) {
    let mount = mount.to_string_lossy();
    if let Err(e) = host.run("/usr/bin/hdiutil", &["detach", "-force", &mount]) {
        tracing::warn!(error = %e, "the disk image stays mounted");
    }
}

/// Installs the verified `file`. Blocking.
pub fn install(
    host: &impl Host,
    kind: &InstallKind,
    file: &Path,
    names: &AppNames,
) -> Result<Installed, InstallError> {
    match kind {
        InstallKind::MacBundle(bundle) => install_bundle(host, bundle, file, names),
        InstallKind::Msi => {
            let exe = std::env::current_exe().map_err(|e| InstallError::Failed(e.to_string()))?;
            Ok(Installed::Quit(msiexec(file, &exe)))
        }
        InstallKind::Deb | InstallKind::Rpm => Err(InstallError::Failed(
            "Packages are updated by the package manager".into(),
        )),
    }
}

/// The installer starts the new version. If it fails or is cancelled, the old
/// one at `exe` is started again; `cmd /c` waits for the result.
fn msiexec(file: &Path, exe: &Path) -> AfterQuit {
    AfterQuit {
        program: "cmd".into(),
        args: vec![
            "/d".into(),
            "/c".into(),
            format!(
                r#"msiexec /i "{}" /passive /norestart {MSI_RELAUNCH}=1 || start "" "{}""#,
                file.display(),
                exe.display()
            ),
        ],
    }
}

/// Waits up to a minute for the process `$1` to end, removes the old bundle
/// `$2` and opens the new one `$3`.
const RELAUNCH: &str = r#"n=0
while /bin/kill -0 "$1" 2>/dev/null; do
  n=$((n + 1)); [ "$n" -lt 300 ] || exit 1
  sleep 0.2
done
rm -rf "$2"
exec /usr/bin/open -n "$3""#;

fn relaunch(pid: u32, old: &Path, bundle: &Path) -> AfterQuit {
    AfterQuit {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            RELAUNCH.into(),
            "stint-relaunch".into(),
            pid.to_string(),
            old.display().to_string(),
            bundle.display().to_string(),
        ],
    }
}

/// The Team ID in the output of `codesign -dv`; `None` for an ad-hoc signature.
fn team_id(codesign: &str) -> Option<&str> {
    codesign
        .lines()
        .find_map(|l| l.strip_prefix("TeamIdentifier="))
        .filter(|team| *team != "not set")
}

fn text(path: &Path) -> Result<&str, InstallError> {
    path.to_str()
        .ok_or_else(|| InstallError::Failed(format!("Unreadable path {}", path.display())))
}

fn install_bundle(
    host: &impl Host,
    bundle: &Path,
    image: &Path,
    names: &AppNames,
) -> Result<Installed, InstallError> {
    let folder = bundle.parent().unwrap_or(bundle);
    let beside = staged(bundle);
    // Leftovers of an earlier install must not mix with the new copy.
    // Another user's app could be exchanged, but then not removed.
    let replaceable = host.can_write(folder) && host.owns(bundle) && host.remove(&beside);
    // Otherwise the copy is only for the check of its signature.
    let copy = if replaceable {
        beside
    } else {
        tracing::info!(folder = %folder.display(), "the app cannot be replaced there");
        image.with_extension("app")
    };
    let checked = stage(host, bundle, image, &copy, names);
    if replaceable && checked.is_ok() {
        match host.exchange(&copy, bundle) {
            Ok(()) => {
                let pid = std::process::id();
                return Ok(Installed::Quit(relaunch(pid, &copy, bundle)));
            }
            Err(e) => tracing::warn!(error = %e, "the app bundle was not replaced"),
        }
    }
    host.remove(&copy);
    checked?;
    host.run("/usr/bin/open", &[text(image)?])
        .map_err(InstallError::Failed)?;
    Ok(Installed::OpenedImage)
}

/// Copies the app out of the disk image to `staged` and checks the copy.
fn stage(
    host: &impl Host,
    bundle: &Path,
    image: &Path,
    staged: &Path,
    names: &AppNames,
) -> Result<(), InstallError> {
    let failed = InstallError::Failed;
    let current = host
        .run("/usr/bin/codesign", &["-dv", text(bundle)?])
        .map_err(failed)?;
    let mount = image.with_file_name(MOUNT);
    let mounted = text(&mount)?;
    let app = mount.join(format!("{}.app", names.name));
    let (app, staged) = (text(&app)?, text(staged)?);
    if mount.exists() {
        // Left by an install whose detach failed.
        detach(host, &mount);
    }
    host.run(
        "/usr/bin/hdiutil",
        &[
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
            mounted,
            text(image)?,
        ],
    )
    .map_err(failed)?;
    let copied = host.run("/usr/bin/ditto", &[app, staged]);
    detach(host, &mount);
    copied.map_err(failed)?;

    let requirement = team_id(&current).map(|team| {
        format!(
            "-R=anchor apple generic and certificate leaf[subject.OU] = \"{team}\" and identifier \"{}\"",
            names.id
        )
    });
    let mut args = vec!["--verify", "--deep", "--strict"];
    args.extend(requirement.as_deref());
    args.push(staged);
    host.run("/usr/bin/codesign", &args)
        .map_err(InstallError::Unverified)?;
    check_system(host, staged)
}

/// Refuses an app that this macOS would not open.
fn check_system(host: &impl Host, app: &str) -> Result<(), InstallError> {
    let plist = format!("{app}/Contents/Info.plist");
    let args = ["-extract", "LSMinimumSystemVersion", "raw", &plist];
    // It fails without the key.
    let Ok(needed) = host.run("/usr/bin/plutil", &args) else {
        return Ok(());
    };
    let system = host
        .run("/usr/bin/sw_vers", &["-productVersion"])
        .map_err(InstallError::Failed)?;
    let numbers = |version: &str| -> Vec<u32> {
        let parts = version.trim().split('.');
        parts.map_while(|part| part.parse().ok()).collect()
    };
    if numbers(&system) < numbers(&needed) {
        return Err(InstallError::OldSystem(needed.trim().to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const NAMES: AppNames = AppNames {
        name: "My App",
        package: "stint",
        id: "com.example.app",
    };

    /// Records the steps; `fails` are the programs' first words that fail.
    #[derive(Default)]
    struct Fake {
        steps: RefCell<Vec<String>>,
        fails: Vec<&'static str>,
        read_only: bool,
        other_owner: bool,
        team: &'static str,
        owners: Vec<(&'static str, &'static str)>,
    }

    impl Host for Fake {
        fn run(&self, program: &str, args: &[&str]) -> Result<String, String> {
            let program = program.rsplit('/').next().unwrap();
            let step = format!("{program} {}", args.join(" "));
            let failed = self.fails.iter().any(|f| step.starts_with(f));
            let output = if step.starts_with("codesign -dv") {
                format!("Identifier=x\nTeamIdentifier={}\n", self.team)
            } else {
                self.owners
                    .iter()
                    .find(|(p, _)| *p == program)
                    .map_or_default(|(_, o)| (*o).to_owned())
            };
            self.steps.borrow_mut().push(step);
            if failed {
                Err("failed".into())
            } else {
                Ok(output)
            }
        }

        fn can_write(&self, _: &Path) -> bool {
            !self.read_only
        }

        fn owns(&self, _: &Path) -> bool {
            !self.other_owner
        }

        fn exchange(&self, a: &Path, b: &Path) -> io::Result<()> {
            let step = format!("exchange {} {}", a.display(), b.display());
            self.steps.borrow_mut().push(step);
            if self.fails.contains(&"exchange") {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            Ok(())
        }

        fn remove(&self, folder: &Path) -> bool {
            let step = format!("remove {}", folder.display());
            self.steps.borrow_mut().push(step);
            !self.fails.contains(&"remove")
        }
    }

    /// Steps with the paths below shortened.
    fn mac(host: &Fake) -> (Result<Installed, InstallError>, Vec<String>) {
        let kind = InstallKind::MacBundle("/Apps/Mine.app".into());
        let result = install(host, &kind, Path::new("/data/new.dmg"), &NAMES);
        // Joined paths have backslashes when the tests run on Windows.
        let steps = host.steps.take();
        (result, steps.iter().map(|s| s.replace('\\', "/")).collect())
    }

    const ATTACH: &str = "hdiutil attach -nobrowse -readonly -noautoopen -mountpoint /data/image.mount /data/new.dmg";

    const MINIMUM: &str =
        "plutil -extract LSMinimumSystemVersion raw /Apps/.stint-update.app/Contents/Info.plist";

    #[test]
    fn app_for_a_newer_system_is_refused() {
        for (needed, system, fits) in [
            ("14.0\n", "13.6.1\n", false),
            ("14.0\n", "14.0\n", true),
            ("9.1\n", "14.0\n", true),
            ("14\n", "26.5\n", true),
        ] {
            let host = Fake {
                owners: vec![("plutil", needed), ("sw_vers", system)],
                ..Fake::default()
            };
            let (result, steps) = mac(&host);
            if fits {
                assert!(matches!(result, Ok(Installed::Quit(_))), "{result:?}");
            } else {
                assert_eq!(result, Err(InstallError::OldSystem("14.0".into())));
                assert_eq!(steps.last().unwrap(), "remove /Apps/.stint-update.app");
            }
        }
        let without = Fake {
            fails: vec!["plutil"],
            ..Fake::default()
        };
        assert!(mac(&without).0.is_ok());
    }

    #[test]
    fn mac_replaces_the_bundle_and_relaunches() {
        let host = Fake {
            team: "ABCDE12345",
            ..Fake::default()
        };
        let (result, steps) = mac(&host);
        assert_eq!(
            steps,
            [
                "remove /Apps/.stint-update.app",
                "codesign -dv /Apps/Mine.app",
                ATTACH,
                "ditto /data/image.mount/My App.app /Apps/.stint-update.app",
                "hdiutil detach -force /data/image.mount",
                "codesign --verify --deep --strict -R=anchor apple generic and certificate \
                 leaf[subject.OU] = \"ABCDE12345\" and identifier \"com.example.app\" \
                 /Apps/.stint-update.app",
                MINIMUM,
                "sw_vers -productVersion",
                "exchange /Apps/.stint-update.app /Apps/Mine.app",
            ]
        );
        let Ok(Installed::Quit(after)) = result else {
            panic!("{result:?}")
        };
        assert_eq!(after.program, "/bin/sh");
        assert_eq!(after.args[3], std::process::id().to_string());
        assert_eq!(after.args[4].replace('\\', "/"), "/Apps/.stint-update.app");
        assert_eq!(after.args[5], "/Apps/Mine.app");
    }

    #[test]
    fn ad_hoc_build_has_no_team_to_compare() {
        let host = Fake {
            team: "not set",
            ..Fake::default()
        };
        let (result, steps) = mac(&host);
        assert!(matches!(result, Ok(Installed::Quit(_))));
        assert!(
            steps.contains(&"codesign --verify --deep --strict /Apps/.stint-update.app".to_owned())
        );
    }

    #[test]
    fn other_signature_stops_the_update() {
        for (read_only, last) in [
            (false, "remove /Apps/.stint-update.app"),
            (true, "remove /data/new.app"),
        ] {
            let host = Fake {
                team: "ABCDE12345",
                fails: vec!["codesign --verify"],
                read_only,
                ..Fake::default()
            };
            let (result, steps) = mac(&host);
            assert!(matches!(result, Err(InstallError::Unverified(_))));
            assert_eq!(steps.last().unwrap(), last);
            assert!(
                !steps
                    .iter()
                    .any(|s| s.starts_with("exchange") || s.starts_with("open"))
            );
        }
    }

    #[test]
    fn unwritable_or_unreplaceable_bundle_opens_the_checked_image() {
        for (fails, read_only, other_owner) in [
            (vec![], true, false),
            (vec![], false, true),
            (vec!["remove"], false, false),
        ] {
            let host = Fake {
                fails,
                read_only,
                other_owner,
                ..Fake::default()
            };
            let (result, steps) = mac(&host);
            assert_eq!(result, Ok(Installed::OpenedImage));
            assert_eq!(
                steps[steps.len() - 5..],
                [
                    "codesign --verify --deep --strict -R=anchor apple generic and certificate \
                     leaf[subject.OU] = \"\" and identifier \"com.example.app\" /data/new.app",
                    "plutil -extract LSMinimumSystemVersion raw /data/new.app/Contents/Info.plist",
                    "sw_vers -productVersion",
                    "remove /data/new.app",
                    "open /data/new.dmg"
                ]
            );
            assert!(!steps.iter().any(|s| s.starts_with("exchange")));
        }

        let refused = Fake {
            fails: vec!["exchange"],
            ..Fake::default()
        };
        let (result, steps) = mac(&refused);
        assert_eq!(result, Ok(Installed::OpenedImage));
        assert_eq!(
            steps[steps.len() - 2..],
            ["remove /Apps/.stint-update.app", "open /data/new.dmg"]
        );
    }

    #[test]
    fn failed_copy_detaches_the_image() {
        let host = Fake {
            fails: vec!["ditto"],
            ..Fake::default()
        };
        let (result, steps) = mac(&host);
        assert!(matches!(result, Err(InstallError::Failed(_))));
        assert_eq!(
            steps[steps.len() - 2..],
            [
                "hdiutil detach -force /data/image.mount",
                "remove /Apps/.stint-update.app"
            ]
        );
    }

    #[test]
    fn leftovers_of_an_install_are_removed() {
        let host = Fake::default();
        let downloads = tempfile::tempdir().unwrap();
        let kind = InstallKind::MacBundle("/Apps/Mine.app".into());
        let removed = |step: &String| step.replace('\\', "/") == "remove /Apps/.stint-update.app";
        clean(&host, &InstallKind::Msi, downloads.path());
        assert!(host.steps.borrow().is_empty());
        clean(&host, &kind, downloads.path());
        let steps = host.steps.take();
        assert!(matches!(&steps[..], [s] if removed(s)), "{steps:?}");

        let mount = downloads.path().join(MOUNT);
        std::fs::create_dir(&mount).unwrap();
        clean(&host, &kind, downloads.path());
        let steps = host.steps.take();
        assert_eq!(
            steps[0],
            format!("hdiutil detach -force {}", mount.display())
        );
        assert!(removed(&steps[1]));
    }

    #[test]
    fn msi_runs_after_quitting() {
        let host = Fake::default();
        let result = install(&host, &InstallKind::Msi, Path::new("new.msi"), &NAMES);
        let Ok(Installed::Quit(after)) = result else {
            panic!("{result:?}")
        };
        assert_eq!(after.program, "cmd");
        let exe = std::env::current_exe().unwrap();
        let line = format!(
            r#"msiexec /i "new.msi" /passive /norestart RELAUNCH=1 || start "" "{}""#,
            exe.display()
        );
        assert_eq!(after.args, ["/d", "/c", &line]);
        assert!(host.steps.borrow().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn failed_msi_starts_the_old_version() {
        let dir = tempfile::tempdir().unwrap();
        // `start` runs a script through another `cmd`, which fails on `&`; an
        // exe has no such limit.
        let old = dir.path().join("with space").join("old.cmd");
        std::fs::create_dir(old.parent().unwrap()).unwrap();
        std::fs::write(&old, "@echo started> \"%~dp0started\"\r\n@exit\r\n").unwrap();
        let mut after = msiexec(&dir.path().join("this & that").join("missing.msi"), &old);
        // No error dialog, which would wait for a click.
        let line = after.args.last_mut().unwrap();
        *line = line.replace("/passive", "/quiet");
        after.spawn().unwrap();
        let started = old.with_file_name("started");
        for _ in 0..300 {
            if started.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let running = ThisComputer.run("tasklist", &["/v", "/fo", "csv"]).unwrap();
        let running: Vec<_> = running
            .lines()
            .filter(|l| l.contains("msiexec") || l.contains("cmd.exe"))
            .collect();
        panic!("the old version was not started; {after:?}; {running:#?}");
    }

    #[test]
    fn packages_are_never_installed() {
        for kind in [InstallKind::Deb, InstallKind::Rpm] {
            let host = Fake::default();
            assert!(install(&host, &kind, Path::new("x"), &NAMES).is_err());
            assert!(host.steps.borrow().is_empty());
        }
    }

    #[test]
    fn manifest_keys() {
        let arch = std::env::consts::ARCH;
        for (kind, key) in [
            (
                InstallKind::MacBundle("/A.app".into()),
                format!("darwin-{arch}"),
            ),
            (InstallKind::Msi, format!("windows-{arch}")),
            (InstallKind::Deb, format!("linux-{arch}-deb")),
            (InstallKind::Rpm, format!("linux-{arch}-rpm")),
        ] {
            assert_eq!(kind.manifest_key(std::env::consts::ARCH), key);
        }
    }

    #[test]
    fn bundle_from_the_executable() {
        let bundle = |exe: &str| bundle_of(Path::new(exe));
        assert_eq!(
            bundle("/Applications/My App.app/Contents/MacOS/stint"),
            Some("/Applications/My App.app".into())
        );
        assert_eq!(bundle("/src/target/debug/stint"), None);
        assert_eq!(bundle("/x/Contents/MacOS/stint"), None);
        assert_eq!(bundle("stint"), None);
    }

    #[test]
    fn msi_from_its_folder() {
        let msi = |exe: &str, folder: &str| is_msi(Path::new(exe), Path::new(folder));
        assert!(msi("/u/Programs/Stint/stint.exe", "/u/programs/stint/"));
        assert!(!msi("/u/scoop/apps/stint/stint.exe", "/u/Programs/Stint/"));
    }

    #[test]
    fn package_from_its_owner() {
        let kind = |owners: &[(&'static str, &'static str)], fails: &[&'static str]| {
            let host = Fake {
                owners: owners.to_vec(),
                fails: fails.to_vec(),
                ..Fake::default()
            };
            package_of(&host, Path::new("/usr/bin/stint"), "stint")
        };
        let deb = ("dpkg", "stint: /usr/bin/stint\n");
        assert_eq!(kind(&[deb], &["rpm"]), Some(InstallKind::Deb));
        let host = Fake {
            owners: vec![deb],
            ..Fake::default()
        };
        let upgraded = package_of(&host, Path::new("/usr/bin/stint (deleted)"), "stint");
        assert_eq!(upgraded, Some(InstallKind::Deb));
        let multiarch = ("dpkg", "stint:amd64: /usr/bin/stint\n");
        assert_eq!(kind(&[multiarch], &["rpm"]), Some(InstallKind::Deb));
        assert_eq!(kind(&[("rpm", "stint")], &["dpkg"]), Some(InstallKind::Rpm));
        assert_eq!(kind(&[], &["dpkg", "rpm"]), None);
        let other = ("dpkg", "other: /usr/bin/stint\n");
        assert_eq!(kind(&[other], &["rpm"]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn starts_in_its_own_process_group() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("group");
        let script = r#"echo $$ $(/bin/ps -o pgid= -p $$) > "$1.new"; mv "$1.new" "$1""#;
        let after = AfterQuit {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                script.into(),
                "x".into(),
                file.display().to_string(),
            ],
        };
        after.spawn().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !file.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let text = std::fs::read_to_string(&file).unwrap();
        let (pid, group) = text.trim().split_once(' ').unwrap();
        assert_eq!(pid, group);
    }

    /// The real script, with a process that ends and `open` replaced.
    #[cfg(target_os = "macos")]
    #[test]
    fn relaunch_waits_then_removes_and_opens() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("o ld"), dir.path().join("n ew"));
        std::fs::create_dir(&old).unwrap();
        let mut running = Command::new("/bin/sleep").arg("0.5").spawn().unwrap();
        let mut after = relaunch(running.id(), &old, &new);
        after.args[1] = after.args[1].replace("/usr/bin/open -n", "/bin/mkdir");
        let waiter = std::thread::spawn(move || running.wait());
        after.spawn().unwrap();
        assert!(old.exists(), "waits");
        waiter.join().unwrap().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !new.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(new.exists() && !old.exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn folders_are_exchanged() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for (folder, file) in [(&a, "new"), (&b, "old")] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join(file), "").unwrap();
        }
        assert!(ThisComputer.owns(&a) && !ThisComputer.owns(Path::new("/usr")));
        ThisComputer.exchange(&a, &b).unwrap();
        assert!(a.join("old").exists() && b.join("new").exists());
    }
}
