//! Facts about the running system, and the few system tools Alpona can start.
use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
    process::Command,
};

/// Names and bundle ids of running programs, lower case.
#[derive(Default)]
pub struct Running(HashSet<String>);

impl Running {
    pub fn now() -> Self {
        let out = Command::new("/bin/ps")
            .args(["-axo", "comm="])
            .output()
            .map(|o| o.stdout)
            .unwrap_or_default();
        let mut set = HashSet::new();
        for line in String::from_utf8_lossy(&out).lines() {
            set.insert(line.rsplit('/').next().unwrap_or(line).to_lowercase());
            // Every bundle in the path, so helpers count for the app that owns them.
            for (at, _) in line.match_indices(".app/") {
                let app = Path::new(&line[..at + 4]);
                set.extend(crate::apps::bundle_id(app).map(|i| i.to_lowercase()));
            }
        }
        Self(set)
    }
    pub fn of(names: &[&str]) -> Self {
        Self(names.iter().map(|n| n.to_lowercase()).collect())
    }
    pub fn has(&self, name: &str) -> bool {
        self.0.contains(&name.to_lowercase())
    }
}

#[derive(Clone, Debug)]
pub struct Volume {
    pub path: PathBuf,
    pub name: String,
    pub total: u64,
    pub free: u64,
}

#[cfg(unix)]
pub fn volume(path: &Path) -> io::Result<Volume> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let unit = s.f_frsize as u64;
    let name = path
        .file_name()
        .map_or("Startup disk".into(), |n| n.to_string_lossy().into_owned());
    Ok(Volume {
        path: path.to_owned(),
        name,
        total: s.f_blocks as u64 * unit,
        free: s.f_bavail as u64 * unit,
    })
}
#[cfg(not(unix))]
pub fn volume(path: &Path) -> io::Result<Volume> {
    Ok(Volume {
        path: path.to_owned(),
        name: path.display().to_string(),
        total: 0,
        free: 0,
    })
}

/// Volumes that Finder hides, such as Recovery.
#[cfg(target_os = "macos")]
fn hidden_volume(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    unsafe { libc::statfs(c.as_ptr(), &mut s) != 0 || s.f_flags & libc::MNT_DONTBROWSE as u32 != 0 }
}
#[cfg(not(target_os = "macos"))]
fn hidden_volume(_: &Path) -> bool {
    false
}

/// The startup disk, then every other mounted disk.
pub fn volumes() -> Vec<Volume> {
    let mut v: Vec<Volume> = volume(Path::new("/")).into_iter().collect();
    for e in std::fs::read_dir("/Volumes")
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = e.path();
        if std::fs::read_link(&path).is_ok_and(|to| to == Path::new("/")) {
            if let Some(root) = v.first_mut() {
                root.name = e.file_name().to_string_lossy().into_owned();
            }
        } else if path.is_dir() && !hidden_volume(&path) {
            v.extend(volume(&path).ok().filter(|v| v.total > 0));
        }
    }
    v
}

/// macOS lets only apps with Full Disk Access open this file.
pub fn full_disk_access() -> bool {
    !cfg!(target_os = "macos")
        || std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok()
}

/// Local Time Machine snapshots, which hold space that no folder shows.
pub fn snapshots() -> Vec<String> {
    let out = Command::new("/usr/bin/tmutil")
        .args(["listlocalsnapshots", "/"])
        .output()
        .map(|o| o.stdout)
        .unwrap_or_default();
    String::from_utf8_lossy(&out)
        .lines()
        .filter(|l| l.starts_with("com.apple.TimeMachine"))
        .map(str::to_owned)
        .collect()
}

pub struct Task {
    pub name: &'static str,
    pub why: &'static str,
    /// Shown to the user as is. Fixed text: nothing from outside is ever put into it.
    pub command: &'static str,
    pub admin: bool,
}

pub fn tasks() -> Vec<Task> {
    let all = [
        Task {
            name: "Refresh network names",
            why: "Clears saved DNS answers. Helps when a website moved and will not open.",
            command: "/usr/bin/dscacheutil -flushcache; /usr/bin/killall -HUP mDNSResponder",
            admin: true,
        },
        Task {
            name: "Repair the Open With menu",
            why: "Rebuilds the list of apps that can open each file type. Helps with missing or repeated entries.",
            command: "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -r -domain local -domain user",
            admin: false,
        },
        Task {
            name: "Rebuild Spotlight",
            why: "Starts the search index again. Helps when search misses files. The Mac is busy for a while.",
            command: "/usr/bin/mdutil -E /",
            admin: true,
        },
        Task {
            name: "Remove local Time Machine snapshots",
            why: "Frees space held by snapshots on this disk. Backups on your backup disk stay.",
            command: "/usr/bin/tmutil deletelocalsnapshots /",
            admin: true,
        },
        Task {
            name: "Homebrew cleanup",
            why: "Homebrew removes its old versions and downloads.",
            command: "/opt/homebrew/bin/brew cleanup -s",
            admin: false,
        },
        Task {
            name: "Docker build cache",
            why: "Docker removes unused build cache. Containers, images and volumes stay. Docker must be running.",
            command: "/usr/local/bin/docker builder prune -f",
            admin: false,
        },
    ];
    all.into_iter()
        .filter(|t| Path::new(t.command.split(' ').next().unwrap()).exists())
        .collect()
}

pub fn run_task(t: &Task) -> Result<String, String> {
    shell(t.command, t.admin)
}

/// Runs a shell line, through the macOS administrator prompt if needed.
fn shell(line: &str, admin: bool) -> Result<String, String> {
    let out = if admin {
        let quoted = line.replace('\\', "\\\\").replace('"', "\\\"");
        Command::new("/usr/bin/osascript")
            .args(["-e", &format!("do shell script \"{quoted}\" with administrator privileges with prompt \"Alpona needs administrator access.\"")])
            .output()
    } else {
        Command::new("/bin/sh").args(["-c", line]).output()
    }
    .map_err(|e| e.to_string())?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_owned();
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        Err(text(&out.stderr))
    }
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Runs this program again as root on a request file. The hash travels in the command itself, so a
/// request that is changed on disk after the user typed the password is refused.
pub fn as_admin(verb: &str, request: &[u8], dir: &Path) -> Result<String, String> {
    let e = |e: io::Error| e.to_string();
    std::fs::create_dir_all(dir).map_err(e)?;
    let file = dir.join(format!("request-{}.json", std::process::id()));
    std::fs::write(&file, request).map_err(e)?;
    let exe = std::env::current_exe().map_err(e)?;
    let line = format!(
        "{} __admin {verb} {} {}",
        quote(&exe.to_string_lossy()),
        quote(&file.to_string_lossy()),
        blake3::hash(request).to_hex()
    );
    let r = shell(&line, true);
    let _ = std::fs::write(&file, b""); // its content is no longer needed
    r
}

/// The root side of [`as_admin`]: returns the request only if it is the approved one.
pub fn admin_request(file: &Path, hash: &str) -> io::Result<Vec<u8>> {
    let data = std::fs::read(file)?;
    if blake3::hash(&data).to_hex().as_str() != hash {
        return Err(io::Error::other(
            "The request changed after it was approved",
        ));
    }
    Ok(data)
}
