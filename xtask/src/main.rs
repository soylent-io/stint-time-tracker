//! Developer tasks. `cargo xtask footprint` measures the release build against
//! the footprint targets in `openspec/config.yaml`; `cargo xtask size-report`
//! checks only a binary's size (CI); `cargo xtask update-manifest` signs a
//! release's installers for the app's updater.

mod size_report;
mod targets;
mod update_manifest;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::time::Duration;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
use tt_core::dirs::APP_ID;
use tt_core::launch::{BACKGROUND_ENV, PROFILE_DIR_ENV};
use tt_platform::single_instance::{self, InstanceKey, Request};

use targets::{Measurements, Targets, fmt_mb};

const USAGE: &str =
    "usage: cargo xtask footprint [--no-build] [--bin PATH] [--settle-secs N] [--cpu-secs N]
       cargo xtask size-report [--installer] FILE [LABEL]
       cargo xtask update-manifest DIR TAG

Builds the release binary, launches it in the background with a throwaway
profile, and reports against the targets in openspec/config.yaml:
  binary size; RSS after the window has been open for --settle-secs (default 10);
  idle CPU over --cpu-secs (default 60) with the window open; RSS --settle-secs
  after the window was closed. Missed targets are warnings; exits 0 unless the
  measurement itself fails.

size-report writes FILE's size against the binary target (installer target with
--installer) as Markdown to $GITHUB_STEP_SUMMARY (stdout without it) and warns
above the target.

update-manifest signs the desktop installers in DIR and writes latest.json and
its signature there. The key is in $UPDATE_SIGNING_KEY, its password in
$UPDATE_SIGNING_KEY_PASSWORD (empty for a key without one).";

struct Options {
    build: bool,
    bin: Option<PathBuf>,
    settle: Duration,
    cpu: Duration,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut opts = Options {
        build: true,
        bin: None,
        settle: Duration::from_secs(10),
        cpu: Duration::from_secs(60),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--no-build" => opts.build = false,
            "--bin" => opts.bin = Some(PathBuf::from(value()?)),
            "--settle-secs" => opts.settle = secs(value()?)?,
            "--cpu-secs" => opts.cpu = secs(value()?)?,
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    Ok(opts)
}

fn secs(s: &str) -> Result<Duration, String> {
    s.parse()
        .map(Duration::from_secs)
        .map_err(|e| format!("bad seconds {s:?}: {e}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((task, rest)) if task == "footprint" => parse_args(rest).and_then(|o| footprint(&o)),
        Some((task, rest)) if task == "size-report" => {
            let (kind, rest) = match rest {
                [flag, rest @ ..] if flag == "--installer" => (size_report::Kind::Installer, rest),
                rest => (size_report::Kind::Binary, rest),
            };
            match rest {
                [file, label @ ..] if label.len() <= 1 && !file.starts_with('-') => {
                    size_report::run(kind, Path::new(file), label.first().map(String::as_str))
                }
                _ => Err(USAGE.to_owned()),
            }
        }
        Some((task, [dir, tag])) if task == "update-manifest" => {
            update_manifest::run(Path::new(dir), tag, &workspace_root())
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in the workspace")
        .to_path_buf()
}

/// Targets from `openspec/config.yaml`.
fn load_targets() -> Result<Targets, String> {
    let config = std::fs::read_to_string(workspace_root().join("openspec/config.yaml"))
        .map_err(|e| format!("reading openspec/config.yaml: {e}"))?;
    Targets::parse(&config)
}

fn footprint(opts: &Options) -> Result<(), String> {
    let root = workspace_root();
    let targets = load_targets()?;

    if opts.build {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "--release", "-p", "tt-app"])
            .current_dir(&root)
            .status()
            .map_err(|e| format!("running cargo build: {e}"))?;
        if !status.success() {
            return Err(format!("cargo build failed: {status}"));
        }
    }
    let bin = opts.bin.clone().unwrap_or_else(|| {
        let target =
            std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
        target
            .join("release")
            .join(format!("stint{}", std::env::consts::EXE_SUFFIX))
    });
    let binary_bytes = std::fs::metadata(&bin)
        .map_err(|e| format!("{}: {e}", bin.display()))?
        .len();
    println!("binary: {}", bin.display());

    let run = measure_process(&bin, opts)?;
    let checks = targets.check(&Measurements {
        binary_bytes,
        rss_window_open_bytes: run.rss_open,
        rss_window_closed_bytes: run.rss_closed,
        idle_cpu_percent: run.cpu_percent,
    });
    println!("{:<20} {:>10}  {:>10}", "check", "measured", "target");
    for c in &checks {
        let verdict = if c.met {
            "ok"
        } else {
            "WARNING: target missed"
        };
        println!(
            "{:<20} {:>10}  {:>10}  {verdict}",
            c.name, c.measured, c.target
        );
    }
    if let Some((open, closed)) = run.footprint {
        println!(
            "macOS physical footprint (Activity Monitor \"Memory\"): window open {}, no window {}",
            fmt_mb(open),
            fmt_mb(closed)
        );
    }
    Ok(())
}

struct Run {
    rss_open: u64,
    rss_closed: u64,
    cpu_percent: f64,
    /// macOS only: `phys_footprint` (window open, closed).
    footprint: Option<(u64, u64)>,
}

fn measure_process(bin: &Path, opts: &Options) -> Result<Run, String> {
    let profile = std::env::temp_dir().join(format!("stint-footprint-{}", std::process::id()));
    let _cleanup = RemoveOnDrop(profile.clone());
    // Skip the first-run welcome window so only the main window is measured;
    // open it at launch on macOS too (menu-bar-only mode opens none).
    let config = profile.join("config");
    std::fs::create_dir_all(&config).map_err(|e| format!("creating profile: {e}"))?;
    std::fs::write(
        config.join("settings.toml"),
        "onboarding_done = true\nmenu_bar_only = false\n",
    )
    .map_err(|e| format!("writing profile settings: {e}"))?;
    let child = Command::new(bin)
        .env(PROFILE_DIR_ENV, &profile)
        .env(BACKGROUND_ENV, "1")
        .spawn()
        .map_err(|e| format!("launching {}: {e}", bin.display()))?;
    let mut child = KillOnDrop(child);
    let pid = child.0.id();
    let mut sys = System::new_with_specifics(RefreshKind::nothing())
        .map_err(|e| format!("sysinfo: {e:?}"))?;
    let mut sample = |child: &mut KillOnDrop| -> Result<(u64, u64), String> {
        if let Ok(Some(status)) = child.0.try_wait() {
            return Err(format!("app exited early: {status}"));
        }
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
            true,
            ProcessRefreshKind::nothing().with_memory().with_cpu(),
        );
        let p = sys
            .process(Pid::from_u32(pid))
            .ok_or("app process not found")?;
        Ok((p.memory(), p.accumulated_cpu_time()))
    };

    println!("window open, settling {}s", opts.settle.as_secs());
    std::thread::sleep(opts.settle);
    let (rss_open, cpu_start) = sample(&mut child)?;
    let footprint_open = phys_footprint(pid);
    println!("measuring idle CPU for {}s", opts.cpu.as_secs());
    std::thread::sleep(opts.cpu);
    let (_, cpu_end) = sample(&mut child)?;

    println!("closing window, settling {}s", opts.settle.as_secs());
    single_instance::send(
        &InstanceKey::in_profile(APP_ID, &profile),
        Request::CloseWindow,
    )
    .map_err(|e| format!("asking the app to close its window: {e}"))?;
    std::thread::sleep(opts.settle);
    let (rss_closed, _) = sample(&mut child)?;
    let footprint_closed = phys_footprint(pid);

    #[allow(clippy::cast_precision_loss)]
    let cpu_percent = (cpu_end - cpu_start) as f64 / opts.cpu.as_millis().max(1) as f64 * 100.0;
    Ok(Run {
        rss_open,
        rss_closed,
        cpu_percent,
        footprint: footprint_open.zip(footprint_closed),
    })
}

/// `phys_footprint` (Activity Monitor's "Memory"); macOS RSS is dominated by
/// shared system frameworks, so this is reported alongside it.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn phys_footprint(pid: u32) -> Option<u64> {
    let pid = i32::try_from(pid).ok()?;
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
    // SAFETY: `info` is a valid, writable `rusage_info_v2` matching the requested flavor.
    let rc = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, info.as_mut_ptr().cast()) };
    // SAFETY: zero-initialized and filled in by the successful call.
    (rc == 0).then(|| unsafe { info.assume_init() }.ri_phys_footprint)
}

#[cfg(not(target_os = "macos"))]
fn phys_footprint(_pid: u32) -> Option<u64> {
    None
}

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
