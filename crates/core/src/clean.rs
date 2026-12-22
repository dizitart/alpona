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
    ".local/share/alpona",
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
];

fn is_or_inside(p: &str, root: &str) -> bool {
    p == root
        || (p.starts_with(root) && (root == "/" || p.as_bytes().get(root.len()) == Some(&b'/')))
}

/// Why `path` must not be touched, or `None`. `path` must be absolute, with links resolved.
pub fn protected(path: &Path, home: &Path) -> Option<&'static str> {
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

#[cfg(unix)]
fn identity(m: &std::fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (m.dev(), m.ino())
}
#[cfg(not(unix))]
fn identity(_: &std::fs::Metadata) -> (u64, u64) {
    (0, 0)
}

#[cfg(unix)]
fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        .is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 })
}
#[cfg(not(unix))]
fn writable(_: &Path) -> bool {
    true
}

fn in_trash(path: &Path) -> bool {
    path.components()
        .any(|c| c.as_os_str() == ".Trash" || c.as_os_str() == ".Trashes")
}

// ---------------------------------------------------------------- planning

/// Resolves links in the parent but not in the last part: a chosen link means the link itself.
fn resolve(path: &Path) -> io::Result<PathBuf> {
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
                let (dev, ino) = identity(&meta);
                let parent = p.path.parent().unwrap_or(&p.path);
                Ok(Item {
                    action: if in_trash(&p.path) {
                        Action::Delete
                    } else {
                        action
                    },
                    needs_admin: !writable(parent)
                        || (meta.is_dir() && !writable(&p.path))
                        || measure.partial,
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
            .sort_by_key(|i| std::cmp::Reverse(i.measure.size));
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
    if identity(&meta) != (item.dev, item.ino) || meta.is_dir() != item.is_dir {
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

#[cfg(not(unix))]
fn act(_: &Item, _: &Path, _: bool) -> io::Result<Option<PathBuf>> {
    // ponytail: refuses on Windows until M9 gives items a real file identity to check.
    Err(io::Error::other(
        "Cleaning is not available on this system yet",
    ))
}

#[cfg(unix)]
fn act(item: &Item, home: &Path, admin: bool) -> io::Result<Option<PathBuf>> {
    match item.action {
        Action::Delete => fd::remove(&item.path, item.dev, item.ino).map(|_| None),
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
        Action::Trash => {
            let to = trash(&item.path)?;
            // The system call takes a path, so confirm that the reviewed item is what moved.
            if let Some(to) = &to
                && identity(&to.symlink_metadata()?) != (item.dev, item.ino)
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

#[cfg(all(unix, not(target_os = "macos")))]
fn trash(_: &Path) -> io::Result<Option<PathBuf>> {
    // ponytail: freedesktop Trash comes with M10.
    Err(io::Error::other(
        "The Trash is not supported on this system yet",
    ))
}

/// Puts a trashed item back. Never overwrites.
pub fn restore(o: &Outcome) -> io::Result<()> {
    let from = o
        .trashed_to
        .as_ref()
        .ok_or_else(|| io::Error::other("This item was not moved to the Trash"))?;
    #[cfg(unix)]
    return fd::rename_new(from, &o.path);
    #[cfg(not(unix))]
    Err(io::Error::other(format!(
        "Cannot restore {} on this system yet",
        from.display()
    )))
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

    #[cfg(target_os = "macos")]
    const NO_LINKS: i32 = libc::O_NOFOLLOW_ANY; // no link anywhere in the path
    #[cfg(not(target_os = "macos"))]
    const NO_LINKS: i32 = libc::O_NOFOLLOW;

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
        let dir = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | NO_LINKS)
            .open(path.parent().ok_or_else(bad)?)?;
        Ok((dir, cstr(path.file_name().ok_or_else(bad)?.as_bytes())?))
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

    /// Renames without ever replacing an existing file. On macOS no link in either path is followed;
    /// the folders are not opened, because macOS blocks opening the Trash without Full Disk Access.
    pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
        let (f, t) = (
            cstr(from.as_os_str().as_bytes())?,
            cstr(to.as_os_str().as_bytes())?,
        );
        #[cfg(target_os = "macos")]
        let r = unsafe {
            const NOFOLLOW_ANY: u32 = 0x10;
            libc::renameatx_np(
                libc::AT_FDCWD,
                f.as_ptr(),
                libc::AT_FDCWD,
                t.as_ptr(),
                libc::RENAME_EXCL | NOFOLLOW_ANY,
            )
        };
        #[cfg(not(target_os = "macos"))]
        let r = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                f.as_ptr(),
                libc::AT_FDCWD,
                t.as_ptr(),
                libc::RENAME_NOREPLACE,
            ) as i32
        };
        ok(r)
    }
}
