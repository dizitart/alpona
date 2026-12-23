//! Alpona's engine: scanning, cleanup rules, duplicates, apps. No UI code here.
pub mod apps;
pub mod clean;
pub mod dupes;
pub mod list;
pub mod rules;
pub mod scan;
pub mod space;
pub mod system;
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
    std::env::home_dir().unwrap_or_else(|| "/".into())
}
