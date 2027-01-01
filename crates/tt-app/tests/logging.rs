//! A log file is created in `<data_dir>/logs`.

use tt_app::logging;

#[test]
fn creates_log_file_in_data_dir() {
    let data_dir = tempfile::tempdir().unwrap();
    let dirs = tt_core::dirs::AppDirs {
        data_dir: data_dir.path().to_path_buf(),
        ..tt_core::dirs::AppDirs::in_profile(data_dir.path())
    };
    logging::init(&dirs.log_dir()).unwrap();
    // A relaunched Android activity starts again in the same process.
    logging::init(&dirs.log_dir()).unwrap();
    tracing::info!("hello from the log test");
    logging::flush();

    let files: Vec<_> = std::fs::read_dir(dirs.log_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().unwrap().to_string_lossy();
    assert!(
        name.starts_with(logging::LOG_FILE_PREFIX) && name.ends_with(".log"),
        "{name}"
    );
    let text = std::fs::read_to_string(&files[0]).unwrap();
    assert!(text.contains("hello from the log test"), "{text}");
}
