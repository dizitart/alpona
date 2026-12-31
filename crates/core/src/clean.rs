//! The only code in Alpona that moves or removes files.
//!
//! selection -> [`Plan::build`] -> review -> [`execute`]. A dry run is the same `execute` call with
//! `dry` set: it makes every check and stops just before the change.
use crate::list::{Kind, list};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Rebuilt automatically.
    Safe,
    /// Probably not needed; look first.
    Review,
    /// Personal or hard to replace. Never preselected.
    Careful,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Trash,
    Delete,
}

/// Something the user or a rule wants gone.
#[derive(Clone, Debug)]
pub struct Pick {
    pub path: PathBuf,
    pub reason: String,
    pub level: Level,
    /// For duplicates: the identical copy that must survive.
    pub keep: Option<PathBuf>,
}

impl Pick {
    pub fn chosen(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            reason: "Chosen by you".into(),
            level: Level::Review,
            keep: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Measure {
    pub size: u64,
    /// Bytes really freed. A minimum: shared clones and hard links count as nothing.
    pub freed: u64,
    pub files: u64,
    pub newest: i64,
    /// Part of the folder could not be read, so the numbers are too low.
    pub partial: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub path: PathBuf,
    pub action: Action,
    pub reason: String,
    pub level: Level,
    pub needs_admin: bool,
    pub measure: Measure,
    pub keep: Option<PathBuf>,
    dev: u64,
    ino: u64,
    #[serde(default)]
    stamp: i64,
    is_dir: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub home: PathBuf,
    pub created: i64,
    pub items: Vec<Item>,
    /// What was asked for but will not be touched, and why.
    pub refused: Vec<(PathBuf, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Done,
    /// Dry run: this would have been done.
    WouldDo,
    Skipped,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Outcome {
    pub path: PathBuf,
    pub action: Action,
    pub status: Status,
    pub detail: String,
    pub freed: u64,
    pub trashed_to: Option<PathBuf>,
}

/// One line of the history file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub time: i64,
    /// "start" is written before acting, so a crash still shows what was under way.
    pub event: String,
    pub outcome: Outcome,
}

// ---------------------------------------------------------------- protection

/// Everything inside these is off limits.
const DEEP: &[&str] = &[
    "/system",
    "/bin",
    "/sbin",
    "/usr",
    "/dev",
    "/etc",
    "/boot",
    "/proc",
    "/sys",
    "/lib",
    "/lib64",
    "/private/etc",
    "/private/var/db",
    "/private/var/vm",
    "/private/var/protected",
    "/private/var/root",
    "/private/var/select",
    "/private/preboot",
    "/library/apple",
    "/library/keychains",
    "/library/security",
    "/library/systemextensions",
    "/library/opendirectory",
    "/library/filesystems",
    "/library/trial",
    "/run/systemd",
    "/run/user",
    "/var/lib",
    "/nix",
    "/lost+found",
];
/// These themselves may not go, but things inside them may.
const SELF: &[&str] = &[
    "/",
    "/applications",
    "/applications/utilities",
    "/library",
    "/users",
    "/users/shared",
    "/volumes",
    "/private",
    "/private/var",
    "/private/var/folders",
    "/private/var/log",
    "/private/tmp",
    "/private/var/tmp",
    "/opt",
    "/opt/homebrew",
    "/usr/local",
    "/cores",
    "/tmp",
    "/var",
    "/home",
    "/root",
    "/mnt",
    "/media",
    "/run",
    "/run/media",
    "/srv",
    "/snap",
    "/var/cache",
    "/var/log",
    "/var/tmp",
];
const HOME_DEEP: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".password-store",
    ".kube",
    ".docker/config.json",
    "library/keychains",
    "library/application support/1password",
    "library/application support/bitwarden",
    "library/application support/alpona",
    "library/accounts",
    "library/identityservices",
    "library/application support/com.apple.tcc",
    ".local/share/keyrings",
    ".local/share/kwalletd",
    ".local/share/alpona",
    ".config/1password",
    ".config/bitwarden",
    ".pki",
];
const HOME_SELF: &[&str] = &[
    "",
    "desktop",
    "documents",
    "downloads",
    "movies",
    "music",
    "pictures",
    "public",
    "library",
    ".trash",
    ".config",
    ".local",
    ".local/share",
    ".cache",
    "applications",
    "library/mobile documents",
    "library/mobile documents/com~apple~clouddocs",
    "library/cloudstorage",
    "videos",
    "templates",
    "snap",
    ".var",
    ".var/app",
    ".config/autostart",
    ".local/bin",
    ".local/state",
    ".local/share/applications",
    ".local/share/trash",
    ".local/share/trash/files",
    ".local/share/trash/info",
];

fn is_or_inside(p: &str, root: &str) -> bool {
    p == root
        || (p.starts_with(root) && (root == "/" || p.as_bytes().get(root.len()) == Some(&b'/')))
}

/// The same three lists for Windows. Written without the drive letter: they hold on every drive.
const WIN_DEEP: &[&str] = &[
    "/windows",
    "/windows.old", // removed through Windows itself, which keeps the way back
    "/boot",
    "/efi",
    "/recovery",
    "/system volume information",
    "/$winreagent",
    "/bootmgr",
    "/bootnxt",
    "/pagefile.sys",
    "/hiberfil.sys",
    "/swapfile.sys",
    "/program files/windowsapps",
    "/program files/windows defender",
    "/program files/windows nt",
    "/program files/common files",
    "/program files (x86)/common files",
    "/programdata/microsoft",
    "/programdata/package cache",
    "/programdata/ssh",
    "/programdata/packages",
];
/// Junk inside the folders above: its content may go, the folder itself may not.
const WIN_OPEN: &[&str] = &[
    "/windows/temp",
    "/windows/logs",
    "/windows/minidump",
    "/windows/softwaredistribution/download",
    "/programdata/microsoft/windows/wer/reportarchive",
    "/programdata/microsoft/windows/wer/reportqueue",
    "/programdata/microsoft/windows/start menu/programs",
];
const WIN_SELF: &[&str] = &[
    "/",
    "/users",
    "/users/public",
    "/program files",
    "/program files (x86)",
    "/programdata",
    "/$recycle.bin",
    "/perflogs",
];
const WIN_HOME_DEEP: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker/config.json",
    "appdata/local/alpona",
    "appdata/local/1password",
    "appdata/local/microsoft/credentials",
    "appdata/local/microsoft/vault",
    "appdata/local/microsoft/identitycache",
    "appdata/local/microsoft/tokenbroker",
    "appdata/local/microsoft/windowsapps",
    "appdata/local/microsoft/windows/usrclass.dat",
    "appdata/roaming/bitwarden",
    "appdata/roaming/microsoft/credentials",
    "appdata/roaming/microsoft/crypto",
    "appdata/roaming/microsoft/protect",
    "appdata/roaming/microsoft/systemcertificates",
    "appdata/roaming/microsoft/vault",
];
const WIN_HOME_SELF: &[&str] = &[
    "",
    "desktop",
    "documents",
    "downloads",
    "music",
    "pictures",
    "videos",
    "movies",
    "favorites",
    "links",
    "contacts",
    "saved games",
    "searches",
    "appdata",
    "appdata/local",
    "appdata/local/microsoft",
    "appdata/local/microsoft/windows",
    "appdata/local/packages",
    "appdata/local/programs",
    "appdata/local/temp",
    "appdata/locallow",
    "appdata/roaming",
    "appdata/roaming/microsoft",
    "appdata/roaming/microsoft/windows/start menu/programs",
    "appdata/roaming/microsoft/windows/start menu/programs/startup",
];

/// [`protected`] for Windows paths. Plain text work, so it is tested on every system.
pub fn protected_windows(path: &str, home: &str) -> Option<&'static str> {
    let low = |s: &str| {
        let s = s.replace('\\', "/").to_lowercase();
        s.trim_end_matches('/').to_owned()
    };
    // (drive, path below it)
    let cut = |s: &str| -> Option<(char, String)> {
        let mut c = s.chars();
        let (drive, colon) = (c.next()?, c.next()?);
        let rest = c.as_str();
        (drive.is_ascii_alphabetic() && colon == ':' && (rest.is_empty() || rest.starts_with('/')))
            .then(|| {
                (
                    drive,
                    if rest.is_empty() {
                        "/".into()
                    } else {
                        rest.to_owned()
                    },
                )
            })
    };
    let Some((drive, p)) = cut(&low(path)) else {
        return Some("Only items on this computer's own drives can be removed");
    };
    // Windows drops a dot or space at the end and reads ":" as a stream: the name would mean another item.
    if p.split('/').skip(1).any(|c| {
        c == ".."
            || c.contains(':')
            || c.ends_with('.')
            || c.ends_with(' ')
            || c.is_empty() && p != "/"
    }) {
        return Some("The path is not absolute");
    }
    let holds = |root: &str| is_or_inside(root, &p);
    let open = WIN_OPEN.iter().any(|d| is_or_inside(&p, d) && p != *d);
    if !open && WIN_DEEP.iter().any(|d| is_or_inside(&p, d) || holds(d)) {
        return Some("Windows needs this");
    }
    if WIN_SELF.iter().any(|d| holds(d)) {
        return Some("This is a standard system folder; choose items inside it");
    }
    let parent = p.rsplit_once('/').map_or("", |x| x.0);
    if parent == "/users" {
        return Some("This is a whole home folder or disk");
    }
    if parent == "/$recycle.bin" {
        return Some("This is a whole Recycle Bin; choose items inside it");
    }
    // Registry files of a user, on any drive and for any user.
    if p.starts_with("/users/")
        && p.split('/')
            .nth(3)
            .is_some_and(|f| f.starts_with("ntuser."))
    {
        return Some("Windows needs this");
    }
    if let Some((home_drive, home)) = cut(&low(home))
        && home_drive == drive
    {
        if WIN_HOME_DEEP.iter().any(|d| {
            let d = format!("{home}/{d}");
            is_or_inside(&p, &d) || holds(&d)
        }) {
            return Some("Passwords, keys or accounts are stored here");
        }
        let direct = parent == home;
        let name = p.rsplit('/').next().unwrap_or("");
        if direct && name.starts_with("onedrive")
            || WIN_HOME_SELF
                .iter()
                .any(|d| holds(format!("{home}/{d}").trim_end_matches('/')))
        {
            return Some("This is one of your main folders; choose items inside it");
        }
    }
    None
}

/// Why `path` must not be touched, or `None`. `path` must be absolute, with links resolved.
pub fn protected(path: &Path, home: &Path) -> Option<&'static str> {
    if cfg!(windows) {
        let me = std::env::current_exe().is_ok_and(|e| e.starts_with(path));
        return protected_windows(&path.to_string_lossy(), &home.to_string_lossy())
            .or(me.then_some("This is Alpona itself"));
    }
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Some("The path is not absolute");
    }
    let Some(p) = path.to_str() else {
        return protected(&PathBuf::from(path.to_string_lossy().into_owned()), home);
    };
    // The default macOS file systems ignore case, so compare that way everywhere: it only protects more.
    let low = |s: &str| {
        let s = s.to_lowercase();
        let s = s
            .strip_prefix("/system/volumes/data")
            .filter(|r| r.is_empty() || r.starts_with('/'))
            .unwrap_or(&s);
        if s.is_empty() {
            "/".to_owned()
        } else {
            s.to_owned()
        }
    };
    let p = low(p);
    let home = low(&home.to_string_lossy());
    // True when the path is the root itself, or contains it.
    let holds = |root: &str| is_or_inside(root, &p);
    let system = "macOS or the system needs this";

    if DEEP
        .iter()
        .any(|d| (is_or_inside(&p, d) && !p.starts_with("/usr/local/")) || holds(d))
    {
        return Some(system);
    }
    if SELF.iter().any(|d| holds(d)) {
        return Some("This is a standard system folder; choose items inside it");
    }
    // Direct children of /Library and ~/Library are shared by all apps.
    let parent = p.rsplit_once('/').map_or("", |x| x.0);
    if parent == "/library" || parent == format!("{home}/library") {
        return Some("This folder is shared by many apps; choose items inside it");
    }
    if parent == "/users" || parent == "/home" || parent == "/volumes" {
        return Some("This is a whole home folder or disk");
    }
    if let Some(rest) = p
        .strip_prefix("/volumes/")
        .and_then(|r| r.split_once('/'))
        .map(|r| r.1)
    {
        let top = rest.split('/').next().unwrap_or("");
        if ["system", "bin", "sbin", "usr", "private", "windows"].contains(&top)
            || ["library", "users", "applications"].contains(&rest)
        {
            return Some("This belongs to a system on another disk");
        }
    }
    if HOME_DEEP.iter().any(|d| {
        let d = format!("{home}/{d}");
        is_or_inside(&p, &d) || holds(&d)
    }) || p.contains("/group containers/")
        && (p.contains("1password") || p.contains("bitwarden"))
    {
        return Some("Passwords, keys or accounts are stored here");
    }
    if HOME_SELF
        .iter()
        .any(|d| holds(format!("{home}/{d}").trim_end_matches('/')))
    {
        return Some("This is one of your main folders; choose items inside it");
    }
    if let Some(at) = p
        .find(".photoslibrary/")
        .or_else(|| p.find(".musiclibrary/"))
    {
        let _ = at;
        return Some("Removing files inside a media library breaks it; use Photos or Music");
    }
    if let Ok(exe) = std::env::current_exe()
        && is_or_inside(&low(&exe.to_string_lossy()), &p)
    {
        return Some("This is Alpona itself");
    }
    None
}

// ---------------------------------------------------------------- measuring

/// Adds up a file or folder without following links or entering other disks.
pub fn measure(path: &Path) -> io::Result<Measure> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_dir() {
        // Ask the parent listing, which knows how many bytes are not shared with clones.
        let (parent, name) = (
            path.parent().unwrap_or(path),
            path.file_name().unwrap_or_default(),
        );
        let found = list(parent, true)
            .ok()
            .and_then(|l| l.entries.into_iter().find(|e| e.name == name));
        return match found {
            Some(e) => Ok(one(&e)),
            None => Ok(Measure {
                size: meta.len(),
                files: 1,
                partial: true,
                ..Default::default()
            }),
        };
    }
    let mut total = Measure {
        newest: modified(&meta),
        ..Default::default()
    };
    let top = list(path, true);
    let dev = match &top {
        Ok(l) => l.dev,
        Err(_) => {
            return Ok(Measure {
                partial: true,
                ..total
            });
        }
    };
    let mut stack = vec![(path.to_owned(), top)];
    while let Some((dir, listing)) = stack.pop() {
        let Ok(listing) = listing else {
            total.partial = true;
            continue;
        };
        if listing.dev != dev {
            return Err(io::Error::other(
                "Another disk is mounted inside this folder",
            ));
        }
        for e in &listing.entries {
            if e.kind == Kind::Dir {
                total.newest = total.newest.max(e.mtime);
                if !e.dataless {
                    let sub = dir.join(&e.name);
                    let l = list(&sub, true);
                    stack.push((sub, l));
                }
            } else {
                let m = one(e);
                total.size += m.size;
                total.freed += m.freed;
                total.files += 1;
                total.newest = total.newest.max(m.newest);
            }
        }
    }
    Ok(total)
}

fn one(e: &crate::list::Entry) -> Measure {
    let freed = if e.links > 1 { 0 } else { e.freed.min(e.size) };
    Measure {
        size: e.size,
        freed,
        files: 1,
        newest: e.mtime,
        partial: false,
    }
}

fn modified(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// What makes a file this file: disk and file number.
#[cfg(unix)]
pub(crate) fn identity(_: &Path, m: &std::fs::Metadata) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Ok((m.dev(), m.ino()))
}
#[cfg(windows)]
pub(crate) fn identity(path: &Path, _: &std::fs::Metadata) -> io::Result<(u64, u64)> {
    crate::win::identity(path)
}

/// Linux gives the number of a deleted file to the next new one, so there the time of the last
/// change to the file's record counts too. Other systems do not reuse numbers.
#[cfg(target_os = "linux")]
fn stamp(m: &std::fs::Metadata) -> i64 {
    use std::os::unix::fs::MetadataExt;
    m.ctime() * 1_000_000_000 + m.ctime_nsec()
}
#[cfg(not(target_os = "linux"))]
fn stamp(_: &std::fs::Metadata) -> i64 {
    0
}

/// A mounted disk is not an item: removing it would empty the disk.
#[cfg(unix)]
fn mounted(path: &Path, m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    m.is_dir()
        && path
            .parent()
            .and_then(|p| p.metadata().ok())
            .is_some_and(|p| p.dev() != m.dev())
}
#[cfg(windows)]
fn mounted(_: &Path, _: &std::fs::Metadata) -> bool {
    false // a mounted disk is a kind of link here, and links are never entered
}

#[cfg(unix)]
fn needs_admin(path: &Path, meta: &std::fs::Metadata) -> bool {
    !writable(path.parent().unwrap_or(path)) || (meta.is_dir() && !writable(path))
}
#[cfg(windows)]
fn needs_admin(path: &Path, _: &std::fs::Metadata) -> bool {
    crate::win::needs_admin(path)
}

#[cfg(unix)]
fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        .is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 })
}

fn in_trash(path: &Path) -> bool {
    path.components().any(|c| {
        let c = c.as_os_str().to_string_lossy();
        c == ".Trash"
            || c == ".Trashes"
            || c.starts_with(".Trash-")
            || c.eq_ignore_ascii_case("$Recycle.Bin")
    }) || path
        .ancestors()
        .any(|a| a.ends_with(".local/share/Trash/files") || a.ends_with(".local/share/Trash/info"))
}

// ---------------------------------------------------------------- planning

/// Resolves links in the parent but not in the last part: a chosen link means the link itself.
#[cfg(windows)]
pub(crate) fn resolve(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(io::Error::other("The path is not absolute"));
    }
    crate::win::real(path, false) // also turns short names such as PROGRA~1 into the real one
}
#[cfg(unix)]
pub(crate) fn resolve(path: &Path) -> io::Result<PathBuf> {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if path.is_absolute() => {
            Ok(std::fs::canonicalize(parent)?.join(name))
        }
        _ => Err(io::Error::other("The path is not absolute")),
    }
}

impl Plan {
    /// Reads the disk and changes nothing.
    pub fn build(picks: Vec<Pick>, action: Action, home: &Path) -> Plan {
        let mut plan = Plan {
            home: home.to_owned(),
            created: crate::now(),
            items: vec![],
            refused: vec![],
        };
        let mut good: Vec<Pick> = Vec::new();
        for mut p in picks {
            match resolve(&p.path) {
                Err(e) => plan.refused.push((p.path, e.to_string())),
                Ok(real) => match protected(&real, home) {
                    Some(why) => plan.refused.push((real, why.into())),
                    None => {
                        p.path = real;
                        good.push(p);
                    }
                },
            }
        }
        // Drop repeats and anything inside another chosen folder. Path order puts parents first.
        good.sort_by(|a, b| a.path.cmp(&b.path));
        let mut kept: Vec<Pick> = Vec::new();
        for p in good {
            if !kept.last().is_some_and(|k| p.path.starts_with(&k.path)) {
                kept.push(p);
            }
        }
        let chosen: Vec<PathBuf> = kept.iter().map(|p| p.path.clone()).collect();
        let built: Vec<Result<Item, (PathBuf, String)>> = kept
            .into_par_iter()
            .map(|p| {
                let fail = |why: String| Err((p.path.clone(), why));
                if let Some(keep) = &p.keep {
                    let keep = resolve(keep).unwrap_or_else(|_| keep.clone());
                    if chosen.iter().any(|c| keep.starts_with(c)) {
                        return fail("Every copy was chosen; one must stay".into());
                    }
                }
                let meta = match std::fs::symlink_metadata(&p.path) {
                    Ok(m) => m,
                    Err(e) => return fail(e.to_string()),
                };
                let measure = match measure(&p.path) {
                    Ok(m) => m,
                    Err(e) => return fail(e.to_string()),
                };
                if mounted(&p.path, &meta) {
                    return fail("This is a whole disk; choose items inside it".into());
                }
                let (dev, ino) = match identity(&p.path, &meta) {
                    Ok(i) => i,
                    Err(e) => return fail(e.to_string()),
                };
                Ok(Item {
                    action: if in_trash(&p.path) {
                        Action::Delete
                    } else {
                        action
                    },
                    needs_admin: needs_admin(&p.path, &meta) || measure.partial,
                    stamp: stamp(&meta),
                    is_dir: meta.is_dir(),
                    measure,
                    dev,
                    ino,
                    reason: p.reason,
                    level: p.level,
                    keep: p.keep,
                    path: p.path,
                })
            })
            .collect();
        for r in built {
            match r {
                Ok(i) => plan.items.push(i),
                Err(r) => plan.refused.push(r),
            }
        }
        plan.items
            .sort_by_key(|i| std::cmp::Reverse(i.measure.freed));
        plan
    }

    pub fn freed(&self) -> u64 {
        self.items.iter().map(|i| i.measure.freed).sum()
    }

    pub fn set_action(&mut self, action: Action) {
        for i in &mut self.items {
            i.action = if in_trash(&i.path) {
                Action::Delete
            } else {
                action
            };
        }
    }
}

// ---------------------------------------------------------------- executing

pub struct Options<'a> {
    pub dry: bool,
    /// True only inside the administrator helper.
    pub admin: bool,
    /// History file. `None` writes no history.
    pub log: Option<&'a Path>,
}

/// Runs the plan item by item. `progress` gets the number finished.
pub fn execute(
    plan: &Plan,
    opt: &Options,
    mut progress: impl FnMut(usize),
) -> io::Result<Vec<Outcome>> {
    let mut log = match opt.log {
        Some(p) if !opt.dry => {
            std::fs::create_dir_all(p.parent().unwrap_or(p))?;
            Some(
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(p)?,
            )
        }
        _ => None,
    };
    let mut out = Vec::new();
    for (n, item) in plan.items.iter().enumerate() {
        let mut o = Outcome {
            path: item.path.clone(),
            action: item.action,
            status: Status::Skipped,
            detail: String::new(),
            freed: 0,
            trashed_to: None,
        };
        let checked = check(item, &plan.home, opt.admin);
        if let Err(why) = checked {
            o.detail = why;
        } else if opt.dry {
            o.status = Status::WouldDo;
            o.freed = item.measure.freed;
        } else {
            // No record, no change: if history cannot be written, stop here.
            record(&mut log, "start", &o)?;
            match act(item, &plan.home, opt.admin) {
                Ok(to) => {
                    o.status = Status::Done;
                    o.freed = item.measure.freed;
                    o.trashed_to = to;
                }
                Err(e) => {
                    o.status = Status::Failed;
                    o.detail = e.to_string();
                }
            }
            // The change is made, so a failure to log it must not hide the remaining results.
            if let Err(e) = record(&mut log, "done", &o) {
                o.detail += &format!(" (history not written: {e})");
            }
        }
        out.push(o);
        progress(n + 1);
    }
    Ok(out)
}

fn record(log: &mut Option<std::fs::File>, event: &str, o: &Outcome) -> io::Result<()> {
    let Some(f) = log else { return Ok(()) };
    let r = Record {
        time: crate::now(),
        event: event.into(),
        outcome: o.clone(),
    };
    writeln!(f, "{}", serde_json::to_string(&r)?)?;
    f.sync_data()
}

/// Adds records for work done by the administrator helper, which writes no history itself.
pub fn note(log: &Path, event: &str, outcomes: &[Outcome]) -> io::Result<()> {
    let mut f = Some(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)?,
    );
    outcomes.iter().try_for_each(|o| record(&mut f, event, o))
}

/// Confirms that the item is still exactly what was reviewed.
fn check(item: &Item, home: &Path, admin: bool) -> Result<(), String> {
    let changed = || "Changed since the review; scan again".to_string();
    if resolve(&item.path).ok().as_ref() != Some(&item.path) {
        return Err(changed());
    }
    if let Some(why) = protected(&item.path, home) {
        return Err(why.into());
    }
    let meta = std::fs::symlink_metadata(&item.path).map_err(|_| "No longer there".to_string())?;
    let id = identity(&item.path, &meta).map_err(|e| e.to_string())?;
    if id != (item.dev, item.ino) || meta.is_dir() != item.is_dir || stamp(&meta) != item.stamp {
        return Err(changed());
    }
    if item.needs_admin && !admin {
        return Err("Needs administrator access".into());
    }
    // Anything new inside a folder was never reviewed. A partial measure cannot be compared.
    if !item.measure.partial {
        let m = measure(&item.path).map_err(|e| e.to_string())?;
        let same = (m.size, m.files, m.newest)
            == (item.measure.size, item.measure.files, item.measure.newest);
        if !same {
            return Err(changed());
        }
    }
    if let Some(keep) = &item.keep {
        let same = crate::dupes::same_content(keep, &item.path).unwrap_or(false);
        if !same {
            return Err("The copy to keep is missing or different".into());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn act(item: &Item, _: &Path, _: bool) -> io::Result<Option<PathBuf>> {
    use crate::win;
    let id = (item.dev, item.ino);
    match item.action {
        Action::Delete => win::remove(&item.path, id).map(|()| None),
        Action::Trash => win::recycle(&item.path, id),
    }
}

#[cfg(unix)]
fn act(item: &Item, home: &Path, admin: bool) -> io::Result<Option<PathBuf>> {
    match item.action {
        Action::Delete => fd::remove(&item.path, item.dev, item.ino).map(|_| None),
        #[cfg(target_os = "macos")]
        Action::Trash if admin => {
            // Root's own Trash is invisible to the user, so move into theirs.
            let name = item.path.file_name().unwrap_or_default();
            let mut to = home.join(".Trash").join(name);
            let mut n = 2;
            while to.symlink_metadata().is_ok() {
                to = home
                    .join(".Trash")
                    .join(format!("{} {n}", name.to_string_lossy()));
                n += 1;
            }
            fd::rename_new(&item.path, &to)?;
            Ok(Some(to))
        }
        #[cfg(not(target_os = "macos"))]
        Action::Trash => {
            let _ = admin; // the same for both: the Trash of the user, not of root
            fd::trash(&item.path, home, (item.dev, item.ino)).map(Some)
        }
        #[cfg(target_os = "macos")]
        Action::Trash => {
            let to = trash(&item.path)?;
            // The system call takes a path, so confirm that the reviewed item is what moved.
            if let Some(to) = &to
                && identity(to, &to.symlink_metadata()?)? != (item.dev, item.ino)
            {
                fd::rename_new(to, &item.path)?;
                return Err(io::Error::other("Changed while moving; it was put back"));
            }
            Ok(to)
        }
    }
}

#[cfg(target_os = "macos")]
fn trash(path: &Path) -> io::Result<Option<PathBuf>> {
    use objc2_foundation::{NSFileManager, NSURL};
    let url =
        NSURL::from_file_path(path).ok_or_else(|| io::Error::other("The path cannot be used"))?;
    let mut to = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut to))
        .map_err(|e| io::Error::other(e.localizedDescription().to_string()))?;
    Ok(to.and_then(|u| u.to_file_path()))
}

/// Puts a trashed item back. Never overwrites.
pub fn restore(o: &Outcome) -> io::Result<()> {
    let from = o
        .trashed_to
        .as_ref()
        .ok_or_else(|| io::Error::other("This item was not moved to the Trash"))?;
    #[cfg(windows)]
    {
        crate::win::rename_new(from, &o.path)?;
        // `$Rxyz` is the item, `$Ixyz` its note for the bin.
        let note = from
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("$R"))
            .map(|n| from.with_file_name(format!("$I{n}")));
        if let Some(n) = note
            && let Ok(id) = crate::win::identity(&n)
        {
            let _ = crate::win::remove(&n, id); // a note without its item is harmless
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    return fd::rename_new(from, &o.path);
    #[cfg(not(any(windows, target_os = "macos")))]
    fd::untrash(from, &o.path)
}

/// Finished removals, newest first.
pub fn history(log: &Path) -> Vec<Record> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let mut v: Vec<Record> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .filter(|r: &Record| r.event == "done")
        .collect();
    v.reverse();
    v
}

/// Removal relative to open folder handles, so that a swapped link cannot redirect it.
#[cfg(unix)]
mod fd {
    #[cfg(not(target_os = "macos"))]
    use std::path::PathBuf;
    use std::{
        ffi::{CStr, CString},
        fs::File,
        io,
        os::{
            fd::{AsRawFd, FromRawFd, IntoRawFd, RawFd},
            unix::{ffi::OsStrExt, fs::OpenOptionsExt},
        },
        path::Path,
    };

    fn cstr(b: &[u8]) -> io::Result<CString> {
        CString::new(b).map_err(io::Error::other)
    }
    fn ok(r: i32) -> io::Result<()> {
        if r == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    fn stat(dir: RawFd, name: &CStr) -> io::Result<libc::stat> {
        let mut st = unsafe { std::mem::zeroed() };
        ok(unsafe { libc::fstatat(dir, name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) })?;
        Ok(st)
    }
    fn parent(path: &Path) -> io::Result<(File, CString)> {
        let bad = || io::Error::other("The path cannot be used");
        let dir = folder(path.parent().ok_or_else(bad)?)?;
        Ok((dir, cstr(path.file_name().ok_or_else(bad)?.as_bytes())?))
    }

    /// Opens a folder and refuses a link anywhere in its path.
    #[cfg(target_os = "macos")]
    fn folder(path: &Path) -> io::Result<File> {
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW_ANY)
            .open(path)
    }
    #[cfg(not(target_os = "macos"))]
    fn folder(path: &Path) -> io::Result<File> {
        let mut at = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_PATH)
            .open("/")?;
        for part in path.components().skip(1) {
            at = step(&at, &cstr(part.as_os_str().as_bytes())?)?;
        }
        Ok(at)
    }
    #[cfg(not(target_os = "macos"))]
    fn step(dir: &File, name: &CStr) -> io::Result<File> {
        let flags = libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let raw = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags) };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_fd(raw) })
    }

    /// Moves an item to the Trash as freedesktop.org describes it: the home Trash on the same
    /// disk, otherwise `.Trash-<user>` at the top of the item's own disk.
    #[cfg(not(target_os = "macos"))]
    pub fn trash(path: &Path, home: &Path, id: (u64, u64)) -> io::Result<PathBuf> {
        use std::os::unix::fs::MetadataExt;
        let owner = home.metadata()?;
        // The home folder must be reached without links too, so use its real place.
        let home = std::fs::canonicalize(home)?;
        let root = if owner.dev() == id.0 {
            home.join(".local/share/Trash")
        } else {
            let mut top = path.parent().unwrap_or(path);
            while let Some(up) = top
                .parent()
                .filter(|u| u.metadata().is_ok_and(|m| m.dev() == id.0))
            {
                top = up;
            }
            top.join(format!(".Trash-{}", owner.uid()))
        };
        for d in ["files", "info"] {
            make_folders(&root.join(d), (owner.uid(), owner.gid()))?;
        }
        let (from, name) = parent(path)?;
        let st = stat(from.as_raw_fd(), &name)?;
        if (st.st_dev as u64, st.st_ino as u64) != id {
            return Err(io::Error::other("Changed since the review; scan again"));
        }
        let (files, info) = (folder(&root.join("files"))?, folder(&root.join("info"))?);
        let plain = path.file_name().unwrap_or_default().as_bytes();
        for n in 1..10_000 {
            let mut to = plain.to_vec();
            if n > 1 {
                to.extend(format!(".{n}").bytes());
            }
            let note = cstr(&[&to[..], b".trashinfo"].concat())?;
            let to_c = cstr(&to)?;
            // Creating the note claims the name.
            let flags =
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
            let raw = unsafe { libc::openat(info.as_raw_fd(), note.as_ptr(), flags, 0o600) };
            if raw < 0 {
                match io::Error::last_os_error() {
                    e if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    e => return Err(e),
                }
            }
            let mut f = unsafe { File::from_raw_fd(raw) };
            let moved = io::Write::write_all(&mut f, note_text(path).as_bytes()).and_then(|()| {
                unsafe { libc::fchown(f.as_raw_fd(), owner.uid(), owner.gid()) };
                rename_at(&from, &name, &files, &to_c)
            });
            match moved {
                Ok(()) => return Ok(root.join("files").join(std::ffi::OsStr::from_bytes(&to))),
                Err(e) => {
                    unsafe { libc::unlinkat(info.as_raw_fd(), note.as_ptr(), 0) };
                    if e.kind() != io::ErrorKind::AlreadyExists {
                        return Err(e);
                    }
                }
            }
        }
        Err(io::Error::other(
            "The Trash has too many items with this name",
        ))
    }

    /// Makes missing folders one by one, never through a link, and gives them to the user.
    #[cfg(not(target_os = "macos"))]
    fn make_folders(path: &Path, owner: (u32, u32)) -> io::Result<()> {
        let mut at = folder(Path::new("/"))?;
        for part in path.components().skip(1) {
            let name = cstr(part.as_os_str().as_bytes())?;
            at = match step(&at, &name) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let (dir, flag) = (at.as_raw_fd(), libc::AT_SYMLINK_NOFOLLOW);
                    ok(unsafe { libc::mkdirat(dir, name.as_ptr(), 0o700) })?;
                    unsafe { libc::fchownat(dir, name.as_ptr(), owner.0, owner.1, flag) };
                    step(&at, &name)?
                }
                r => r?,
            };
        }
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    fn note_text(path: &Path) -> String {
        let mut p = String::new();
        for b in path.as_os_str().as_bytes() {
            if b.is_ascii_alphanumeric() || b"/-._~".contains(b) {
                p.push(*b as char);
            } else {
                p += &format!("%{b:02X}");
            }
        }
        let t = unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut t = std::mem::zeroed();
            libc::localtime_r(&now, &mut t);
            t
        };
        format!(
            "[Trash Info]\nPath={p}\nDeletionDate={:04}-{:02}-{:02}T{:02}:{:02}:{:02}\n",
            t.tm_year + 1900,
            t.tm_mon + 1,
            t.tm_mday,
            t.tm_hour,
            t.tm_min,
            t.tm_sec
        )
    }

    /// Moves an item back and drops its note.
    #[cfg(not(target_os = "macos"))]
    pub fn untrash(from: &Path, to: &Path) -> io::Result<()> {
        let ((a, name), (b, new)) = (parent(from)?, parent(to)?);
        rename_at(&a, &name, &b, &new)?;
        if let Some(info) = from.parent().and_then(Path::parent).map(|r| r.join("info"))
            && let Ok(dir) = folder(&info)
        {
            let note = cstr(&[name.as_bytes(), b".trashinfo"].concat())?;
            unsafe { libc::unlinkat(dir.as_raw_fd(), note.as_ptr(), 0) };
        }
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    fn rename_at(a: &File, name: &CStr, b: &File, new: &CStr) -> io::Result<()> {
        ok(unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                a.as_raw_fd(),
                name.as_ptr(),
                b.as_raw_fd(),
                new.as_ptr(),
                libc::RENAME_NOREPLACE,
            ) as i32
        })
    }

    pub fn remove(path: &Path, dev: u64, ino: u64) -> io::Result<()> {
        let (dir, name) = parent(path)?;
        let st = stat(dir.as_raw_fd(), &name)?;
        if (st.st_dev as u64, st.st_ino as u64) != (dev, ino) {
            return Err(io::Error::other("Changed since the review; scan again"));
        }
        remove_at(dir.as_raw_fd(), &name, &st)
    }

    fn remove_at(dir: RawFd, name: &CStr, st: &libc::stat) -> io::Result<()> {
        if st.st_mode & libc::S_IFMT != libc::S_IFDIR {
            return ok(unsafe { libc::unlinkat(dir, name.as_ptr(), 0) });
        }
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let raw = unsafe { libc::openat(dir, name.as_ptr(), flags) };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let sub = unsafe { File::from_raw_fd(raw) };
        for child in names(&sub)? {
            let c = stat(sub.as_raw_fd(), &child)?;
            if c.st_dev != st.st_dev {
                return Err(io::Error::other(
                    "Another disk is mounted inside this folder",
                ));
            }
            remove_at(sub.as_raw_fd(), &child, &c)?;
        }
        ok(unsafe { libc::unlinkat(dir, name.as_ptr(), libc::AT_REMOVEDIR) })
    }

    fn names(dir: &File) -> io::Result<Vec<CString>> {
        let d = unsafe { libc::fdopendir(dir.try_clone()?.into_raw_fd()) };
        if d.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut v = Vec::new();
        loop {
            let e = unsafe { libc::readdir(d) };
            if e.is_null() {
                break;
            }
            let n = unsafe { CStr::from_ptr((*e).d_name.as_ptr()) };
            if n.to_bytes() != b"." && n.to_bytes() != b".." {
                v.push(n.to_owned());
            }
        }
        unsafe { libc::closedir(d) };
        Ok(v)
    }

    /// Renames without ever replacing an existing file. No link in either path is followed;
    /// the folders are not opened, because macOS blocks opening the Trash without Full Disk Access.
    #[cfg(target_os = "macos")]
    pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        let (f, t) = (
            cstr(from.as_os_str().as_bytes())?,
            cstr(to.as_os_str().as_bytes())?,
        );
        ok(unsafe {
            const NOFOLLOW_ANY: u32 = 0x10;
            libc::renameatx_np(
                libc::AT_FDCWD,
                f.as_ptr(),
                libc::AT_FDCWD,
                t.as_ptr(),
                libc::RENAME_EXCL | NOFOLLOW_ANY,
            )
        })
    }
}
