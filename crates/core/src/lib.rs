//! Alpona's engine: scanning, cleanup rules, duplicates, apps. No UI code here.
pub mod apps;
pub mod clean;
pub mod dupes;
pub mod list;
pub mod rules;
pub mod scan;
pub mod space;
pub mod system;
pub mod update;
#[cfg(windows)]
pub mod win;

/// 1234567 -> "1.2 MB". Decimal units, as Finder shows them.
pub fn human(bytes: u64) -> String {
    let (mut v, mut unit) = (bytes as f64, "B");
    for next in ["KB", "MB", "GB", "TB"] {
        if v < 999.5 {
            break;
        }
        v /= 1000.0;
        unit = next;
    }
    if unit == "B" || v >= 99.95 {
        format!("{v:.0} {unit}")
    } else {
        format!("{v:.1} {unit}")
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn home() -> std::path::PathBuf {
    true_path(std::env::home_dir().unwrap_or_else(|| "/".into()))
}

/// The path without links or short names such as `RUNNER~1`. Items are compared in this spelling, so a home
/// folder in any other would leave Documents and the like unprotected.
pub fn true_path(path: std::path::PathBuf) -> std::path::PathBuf {
    #[cfg(windows)]
    let real = win::real(&path, true);
    #[cfg(unix)]
    let real = std::fs::canonicalize(&path);
    real.unwrap_or(path)
}

#[cfg(all(test, unix))]
#[test]
fn home_behind_a_link_is_protected() {
    let t = true_path(std::env::temp_dir()).join(format!("alpona-home-{}", std::process::id()));
    std::fs::create_dir_all(t.join("real/Documents")).unwrap();
    std::os::unix::fs::symlink(t.join("real"), t.join("link")).unwrap();
    let home = true_path(t.join("link"));
    let refused = clean::protected(&t.join("real/Documents"), &home);
    std::fs::remove_dir_all(&t).unwrap();
    assert!(home.ends_with("real") && refused.is_some());
}
