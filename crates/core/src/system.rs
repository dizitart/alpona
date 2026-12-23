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

/// A command that opens no console window on Windows.
pub fn quiet(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    c
}

impl Running {
    #[cfg(windows)]
    pub fn now() -> Self {
        let names = crate::win::programs().into_iter().map(|n| n.to_lowercase());
        Self(
            names
                .map(|n| n.strip_suffix(".exe").unwrap_or(&n).to_owned())
                .collect(),
        )
    }
    /// `/proc` also tells the real program behind a changed or shortened process name.
    #[cfg(target_os = "linux")]
    pub fn now() -> Self {
        let mut set = HashSet::new();
        for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            if let Ok(n) = std::fs::read_to_string(e.path().join("comm")) {
                set.insert(n.trim().to_lowercase());
            }
            if let Ok(p) = std::fs::read_link(e.path().join("exe"))
                && let Some(n) = p.file_name()
            {
                set.insert(n.to_string_lossy().to_lowercase());
            }
        }
        Self(set)
    }
    #[cfg(target_os = "macos")]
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
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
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
#[cfg(windows)]
pub fn volume(path: &Path) -> io::Result<Volume> {
    let (total, free) = crate::win::space(path)?;
    let name = match path.file_name() {
        Some(n) => n.to_string_lossy().into_owned(),
        None => {
            let drive = path.display().to_string();
            let drive = drive.trim_end_matches('\\');
            format!(
                "{} ({drive})",
                crate::win::label(path).unwrap_or("Local Disk".into())
            )
        }
    };
    Ok(Volume {
        path: path.to_owned(),
        name,
        total,
        free,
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
/// The startup disk, then every other disk.
#[cfg(windows)]
pub fn volumes() -> Vec<Volume> {
    let system = std::env::var("SystemDrive").unwrap_or("C:".into());
    let mut v: Vec<Volume> = crate::win::drives()
        .iter()
        .filter_map(|d| volume(d).ok())
        .collect();
    v.retain(|v| v.total > 0);
    v.sort_by_key(|v| !v.path.to_string_lossy().starts_with(&system));
    v
}

#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq)]
struct Mount {
    path: PathBuf,
    /// The part of the disk that is shown here; not `/` for a bind mount or a btrfs subvolume.
    part: String,
    kind: String,
    disk: String,
}

/// Reads `/proc/self/mountinfo`.
#[cfg(target_os = "linux")]
fn mounts(text: &str) -> Vec<Mount> {
    // Spaces and other special characters are written as \\040.
    let plain = |s: &str| {
        let mut out = String::new();
        let mut rest = s;
        while let Some(at) = rest.find('\\') {
            out += &rest[..at];
            match rest
                .get(at + 1..at + 4)
                .and_then(|o| u8::from_str_radix(o, 8).ok())
            {
                Some(c) => (out.push(c as char), rest = &rest[at + 4..]),
                None => (out.push('\\'), rest = &rest[at + 1..]),
            };
        }
        out + rest
    };
    text.lines()
        .filter_map(|l| {
            let (left, right) = l.split_once(" - ")?;
            let mut left = left.split(' ').skip(3);
            let (part, path) = (plain(left.next()?), plain(left.next()?).into());
            let mut right = right.split(' ');
            let (kind, disk) = (right.next()?.to_owned(), plain(right.next()?));
            Some(Mount {
                path,
                part,
                kind,
                disk,
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn now_mounted() -> Vec<Mount> {
    mounts(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default())
}

/// For a scan that starts at `root`: folders below it that are other parts of the same disk
/// (btrfs subvolumes such as /home), and folders that show files already seen elsewhere.
#[cfg(target_os = "linux")]
pub fn same_disk(root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    split_mounts(now_mounted(), root)
}
#[cfg(target_os = "linux")]
fn split_mounts(all: Vec<Mount>, root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let Some(disk) = all
        .iter()
        .filter(|m| root.starts_with(&m.path))
        .max_by_key(|m| m.path.as_os_str().len())
        .map(|m| m.disk.clone())
    else {
        return (vec![], vec![]);
    };
    let (mut same, mut twice) = (vec![], vec![]);
    let mut seen: Vec<String> = Vec::new();
    for m in all.into_iter().filter(|m| m.disk == disk) {
        // Anything but a btrfs subvolume shows one tree, so a second mount repeats it.
        let known = seen.iter().any(|p| m.kind != "btrfs" || *p == m.part);
        if m.path.starts_with(root) && m.path != root {
            if known { &mut twice } else { &mut same }.push(m.path);
        }
        seen.push(m.part);
    }
    (same, twice)
}

/// The startup disk, then every other mounted disk. Not system parts, and each disk once.
#[cfg(target_os = "linux")]
pub fn volumes() -> Vec<Volume> {
    const REAL: &[&str] = &[
        "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "zfs", "jfs", "bcachefs", "vfat", "exfat",
        "ntfs", "ntfs3", "fuseblk", "hfsplus",
    ];
    let mut v: Vec<Volume> = volume(Path::new("/")).into_iter().collect();
    if let Some(root) = v.first_mut() {
        root.name = "Startup disk".into();
    }
    let all = now_mounted();
    let mut seen: Vec<&str> = all
        .iter()
        .filter(|m| m.path == Path::new("/"))
        .map(|m| &*m.disk)
        .collect();
    for m in &all {
        let system = ["/boot", "/snap", "/var/lib", "/etc", "/usr", "/sys"]
            .iter()
            .any(|s| m.path.starts_with(s));
        if REAL.contains(&&*m.kind) && !system && m.path.is_dir() && !seen.contains(&&*m.disk) {
            seen.push(&m.disk);
            v.extend(volume(&m.path).ok().filter(|v| v.total > 0));
        }
    }
    v
}

/// The startup disk, then every other mounted disk.
#[cfg(target_os = "macos")]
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

pub struct Task {
    pub name: &'static str,
    pub why: &'static str,
    /// Shown to the user as is. Fixed text: nothing from outside is ever put into it.
    pub command: &'static str,
    pub admin: bool,
}

#[cfg(windows)]
pub fn tasks() -> Vec<Task> {
    vec![
        Task {
            name: "Clean up old Windows components",
            why: "Windows removes replaced versions of its own files. This can take many minutes. Updates installed so far can no longer be removed one by one.",
            command: "Dism.exe /Online /Cleanup-Image /StartComponentCleanup",
            admin: true,
        },
        Task {
            name: "Refresh network names",
            why: "Clears saved DNS answers. Helps when a website moved and will not open.",
            command: "ipconfig.exe /flushdns",
            admin: false,
        },
        Task {
            name: "Repair Windows files",
            why: "Checks the files of Windows and replaces damaged ones. Helps when Windows itself misbehaves. Takes many minutes.",
            command: "sfc.exe /scannow",
            admin: true,
        },
        Task {
            name: "Reset the Microsoft Store cache",
            why: "Helps when the Store does not open or download.",
            command: "wsreset.exe -i",
            admin: false,
        },
    ]
}

#[cfg(target_os = "linux")]
pub fn tasks() -> Vec<Task> {
    let task = |name, why, command, admin| Task {
        name,
        why,
        command,
        admin,
    };
    let all = [
        task(
            "Shorten the system journal",
            "Removes log entries older than two weeks.",
            "/usr/bin/journalctl --vacuum-time=2weeks",
            true,
        ),
        task(
            "Empty the APT cache",
            "Removes package files that are already installed. They can be downloaded again.",
            "/usr/bin/apt-get clean",
            true,
        ),
        task(
            "Empty the DNF cache",
            "Removes package files and lists. They are downloaded again when needed.",
            "/usr/bin/dnf clean all",
            true,
        ),
        task(
            "Remove packages nothing needs",
            "APT removes parts that came with software you have since removed, old kernels included.",
            "/usr/bin/apt-get -y autoremove --purge",
            true,
        ),
        task(
            "Remove unused Flatpak parts",
            "Removes runtimes that no installed app uses.",
            "/usr/bin/flatpak uninstall --unused -y --noninteractive",
            false,
        ),
        task(
            "Rebuild the font list",
            "Helps when a new font does not show up.",
            "/usr/bin/fc-cache -f",
            false,
        ),
        task(
            "Refresh network names",
            "Clears saved DNS answers. Helps when a website moved and will not open.",
            "/usr/bin/resolvectl flush-caches",
            false,
        ),
        task(
            "Docker build cache",
            "Docker removes unused build cache. Containers, images and volumes stay. Docker must be running.",
            "/usr/bin/docker builder prune -f",
            false,
        ),
    ];
    all.into_iter()
        .filter(|t| Path::new(t.command.split(' ').next().unwrap()).exists())
        .collect()
}

#[cfg(target_os = "macos")]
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

/// Runs one of the fixed tasks. `dir` is only used where an administrator is asked for on Windows.
pub fn run_task(t: &Task, dir: &Path) -> Result<String, String> {
    if cfg!(windows) && t.admin {
        return as_admin("task", t.name.as_bytes(), dir);
    }
    shell(t.command, t.admin)
}

/// The elevated side of a Windows task: the request holds a name, never a command.
pub fn run_task_named(name: &[u8]) -> Result<String, String> {
    let t = tasks()
        .into_iter()
        .find(|t| t.name.as_bytes() == name)
        .ok_or("Unknown task")?;
    shell(t.command, false)
}

/// Runs a shell line, as administrator if needed: the system shows its own password prompt.
fn shell(line: &str, admin: bool) -> Result<String, String> {
    let out = if cfg!(windows) {
        let mut words = line.split(' ');
        quiet(words.next().unwrap_or("")).args(words).output()
    } else if !admin {
        Command::new("/bin/sh").args(["-c", line]).output()
    } else if cfg!(target_os = "macos") {
        let quoted = line.replace('\\', "\\\\").replace('"', "\\\"");
        Command::new("/usr/bin/osascript")
            .args(["-e", &format!("do shell script \"{quoted}\" with administrator privileges with prompt \"Alpona needs administrator access.\"")])
            .output()
    } else {
        Command::new("/usr/bin/pkexec").args(["/bin/sh", "-c", line]).output()
    }
    .map_err(|e| e.to_string())?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_owned();
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        // Windows tools report problems on the normal output.
        Err([text(&out.stderr), text(&out.stdout)]
            .into_iter()
            .find(|t| !t.is_empty())
            .unwrap_or("It ended with an error".into()))
    }
}

#[cfg(unix)]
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
    #[cfg(windows)]
    let r = crate::win::elevated(verb, &file, blake3::hash(request).to_hex().as_str());
    #[cfg(unix)]
    let r = as_root(verb, &file, blake3::hash(request).to_hex().as_str());
    let _ = std::fs::write(&file, b""); // its content is no longer needed
    r
}

#[cfg(unix)]
fn as_root(verb: &str, file: &Path, hash: &str) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let line = format!(
        "{} __admin {verb} {} {}",
        quote(&exe.to_string_lossy()),
        quote(&file.to_string_lossy()),
        hash
    );
    shell(&line, true)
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn mount_table() {
        let text = "22 1 0:20 /root / rw - btrfs /dev/sda2 rw,subvol=/root
23 22 0:20 /home /home rw shared:1 - btrfs /dev/sda2 rw,subvol=/home
24 22 0:20 /home /mnt/again rw - btrfs /dev/sda2 rw
25 22 8:17 / /media/me/My\\040Disk rw - ext4 /dev/sdb1 rw
26 22 0:5 / /proc rw - proc proc rw";
        let m = mounts(text);
        assert_eq!(m[3].path, Path::new("/media/me/My Disk"));
        let p = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            split_mounts(m, Path::new("/")),
            (p(&["/home"]), p(&["/mnt/again"]))
        );
        // A bind mount on ext4 shows the same files twice.
        let bind = "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n2 1 8:1 /srv/a /b rw - ext4 /dev/sda1 rw";
        assert_eq!(
            split_mounts(mounts(bind), Path::new("/")),
            (vec![], p(&["/b"]))
        );
    }
}
