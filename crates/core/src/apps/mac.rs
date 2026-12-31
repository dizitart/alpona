//! Apps on macOS: bundles, matched to their data by bundle id.
use super::{App, Startup, guess, plain};
use crate::clean::{Level, Pick};
use rayon::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command,
};

fn info(app: &Path) -> Option<plist::Dictionary> {
    plist::Value::from_file(app.join("Contents/Info.plist"))
        .ok()?
        .into_dictionary()
}

/// The app's picture as PNG, about 128 pixels wide. `None` when it is not a plain icon file.
pub fn icon(app: &App) -> Option<Vec<u8>> {
    let app = &app.path;
    let d = info(app)?;
    let name = d.get("CFBundleIconFile")?.as_string()?;
    let res = app.join("Contents/Resources");
    // The name comes from the app, so it may not lead out of its own folder.
    let file = res.join(Path::new(name).file_name()?);
    let file = if file.extension().is_some_and(|e| e == "icns") {
        file
    } else {
        res.join(format!("{}.icns", file.file_name()?.to_string_lossy()))
    };
    png_in_icns(&std::fs::read(file).ok()?)
}

/// An icns file is a list of (4-letter kind, length with this header, data).
fn png_in_icns(data: &[u8]) -> Option<Vec<u8>> {
    let mut best: Option<(usize, &[u8])> = None;
    let mut rest = data.strip_prefix(b"icns")?.get(4..)?;
    while rest.len() >= 8 {
        let len = u32::from_be_bytes(rest[4..8].try_into().ok()?) as usize;
        let body = rest.get(8..len)?;
        // Best size first: 128, 256, 64, 512.
        let kinds: [&[u8]; 6] = [b"ic07", b"ic13", b"ic08", b"ic12", b"ic09", b"ic14"];
        if let Some(rank) = kinds.iter().position(|k| *k == &rest[..4])
            && body.starts_with(b"\x89PNG")
            && best.is_none_or(|b| rank < b.0)
        {
            best = Some((rank, body));
        }
        rest = &rest[len..];
    }
    best.map(|b| b.1.to_vec())
}

pub fn bundle_id(app: &Path) -> Option<String> {
    info(app)?
        .get("CFBundleIdentifier")?
        .as_string()
        .map(str::to_owned)
}

/// Third-party apps, largest first. Apple's own apps are left out: macOS manages those.
pub fn installed(home: &Path) -> Vec<App> {
    let mut found = Vec::new();
    for root in [
        Path::new("/Applications").to_owned(),
        home.join("Applications"),
    ] {
        for e in std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
        {
            if e.extension().is_some_and(|x| x == "app") {
                found.push(e);
            } else if e.is_dir() {
                found.extend(
                    std::fs::read_dir(e)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|x| x == "app")),
                );
            }
        }
    }
    let mut apps: Vec<App> = found
        .into_par_iter()
        .filter_map(|path| {
            let d = info(&path)?;
            let s = |k: &str| {
                d.get(k)
                    .and_then(|v| v.as_string())
                    .unwrap_or_default()
                    .to_owned()
            };
            let id = s("CFBundleIdentifier");
            if id.is_empty() || id.starts_with("com.apple.") {
                return None;
            }
            let size = crate::clean::measure(&path).map_or(0, |m| m.size);
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(App {
                name,
                id,
                version: s("CFBundleShortVersionString"),
                size,
                path,
                remover: None,
            })
        })
        .collect();
    apps.sort_by_key(|a| std::cmp::Reverse(a.size));
    apps
}

const HOME_DIRS: &[&str] = &[
    "Application Scripts",
    "Application Support",
    "Caches",
    "Containers",
    "Cookies",
    "Group Containers",
    "HTTPStorages",
    "LaunchAgents",
    "LaunchDaemons",
    "Logs",
    "Preferences",
    "Preferences/ByHost",
    "PreferencePanes",
    "Internet Plug-Ins",
    "QuickLook",
    "Saved Application State",
    "Services",
    "SyncedPreferences",
    "WebKit",
];
/// Crash and usage reports, named after the app with a date or id behind it.
const REPORTS: &[&str] = &[
    "Application Support/CrashReporter",
    "Logs/DiagnosticReports",
];
const ROOT_DIRS: &[&str] = &[
    "Application Support",
    "Caches",
    "LaunchAgents",
    "LaunchDaemons",
    "Logs",
    "Preferences",
    "PreferencePanes",
    "PrivilegedHelperTools",
    "QuickLook",
];

fn stem(file: &str) -> &str {
    const ENDS: &[&str] = &[
        ".plist",
        ".savedState",
        ".binarycookies",
        ".prefPane",
        ".qlgenerator",
        ".plugin",
        ".workflow",
    ];
    ENDS.iter()
        .find_map(|s| file.strip_suffix(s))
        .unwrap_or(file)
}

/// The bundle id inside a name: group containers put a team id or "group." in front.
fn bare(file: &str) -> &str {
    let f = stem(file);
    let f = f.strip_prefix("group.").unwrap_or(f);
    match f.split_once('.') {
        Some((team, rest))
            if team.len() == 10 && team.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            rest.strip_prefix("group.").unwrap_or(rest)
        }
        _ => f,
    }
}

/// True when `file` belongs to bundle `id`: the id itself or a sub-id such as `id.helper`.
fn owned(file: &str, id: &str) -> bool {
    let (bare, id) = (bare(file).to_lowercase(), id.to_lowercase());
    bare == id || bare.strip_prefix(&id).is_some_and(|r| r.starts_with('.'))
}

/// True for `Draw_2026-01-02-030405_Mac.ips` when the app is called Draw.
fn report_of(file: &str, name: &str) -> bool {
    file.strip_prefix(name)
        .and_then(|r| r.strip_prefix(['-', '_']))
        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_hexdigit()))
}

fn read(dir: PathBuf) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(dir).into_iter().flatten().flatten()
}

fn roots(home: &Path) -> Vec<PathBuf> {
    let tmp = std::env::temp_dir(); // .../T; the per-user cache folder is its neighbour C
    HOME_DIRS
        .iter()
        .map(|d| home.join("Library").join(d))
        .chain(ROOT_DIRS.iter().map(|d| Path::new("/Library").join(d)))
        .chain([tmp.with_file_name("C"), tmp])
        .collect()
}

/// The names an app is known by.
pub fn aliases(app: &App) -> Vec<String> {
    vec![plain(&app.name), plain(&app.id)]
}

/// Every app and command on this Mac. `None` when Spotlight is off and cannot tell.
pub fn present(all: &[App], home: &Path) -> Option<HashSet<String>> {
    let found = spotlight();
    if found.is_empty() {
        return None;
    }
    let mut v: HashSet<String> = all.iter().flat_map(aliases).collect();
    for (path, id) in found {
        v.insert(plain(&id));
        // One app of a maker is enough to leave the maker's other files alone: they may be shared.
        v.insert(plain(&id.splitn(3, '.').take(2).collect::<String>()));
        v.insert(plain(&Path::new(&path).file_stem()?.to_string_lossy()));
    }
    for d in [
        "/usr/bin",
        "/usr/local/bin",
        "/opt/homebrew/bin",
        "/opt/local/bin",
    ]
    .map(PathBuf::from)
    .into_iter()
    .chain([".local/bin", ".cargo/bin", "bin", "go/bin", ".bun/bin"].map(|d| home.join(d)))
    {
        v.extend(read(d).map(|e| plain(&e.file_name().to_string_lossy())));
    }
    v.remove("");
    Some(v)
}

/// What an app leaves behind. A match by id is trusted; a match by name only is marked careful.
pub fn leftovers(app: &App, all: &[App], home: &Path, _gone: bool) -> Vec<Pick> {
    let mut out = Vec::new();
    let mut add = |path, reason: &str, level| {
        out.push(Pick {
            path,
            reason: reason.into(),
            level,
            keep: None,
        })
    };
    // Another installed app with the same or a longer id owns its own files.
    let others: Vec<&App> = all
        .iter()
        .filter(|o| o.path != app.path && (o.id.len() > app.id.len() || o.id == app.id))
        .collect();
    let only = !all.iter().any(|o| o.path != app.path && o.name == app.name);
    const NAME: &str = "Same name as this app; check first";
    for dir in roots(home) {
        let nested = ["Application Support", "Caches", "Logs"]
            .iter()
            .any(|n| dir.ends_with(n));
        for e in read(dir) {
            let file = e.file_name().to_string_lossy().into_owned();
            if owned(&file, &app.id) {
                if !others.iter().any(|o| owned(&file, &o.id)) {
                    add(e.path(), "Data of this app", Level::Safe);
                }
            } else if only && stem(&file) == app.name {
                add(e.path(), NAME, Level::Careful);
            } else if only && nested && !file.starts_with("com.apple.") {
                // Maker/App, as in Google/Chrome for "Google Chrome".
                for sub in read(e.path()) {
                    let name = sub.file_name().to_string_lossy().into_owned();
                    if name == app.name || format!("{file} {name}") == app.name {
                        add(sub.path(), NAME, Level::Careful);
                    }
                }
            }
        }
    }
    if only {
        for d in REPORTS.iter().map(|d| home.join("Library").join(d)) {
            for e in read(d).filter(|e| report_of(&e.file_name().to_string_lossy(), &app.name)) {
                add(e.path(), "Crash report of this app", Level::Review);
            }
        }
        // Tools that follow the Unix habit instead.
        for p in super::dot_folders(home, &[&app.name]) {
            add(p, NAME, Level::Careful);
        }
    }
    out
}

/// Path and id of every app macOS knows about, wherever it is, so that none is taken for removed.
fn spotlight() -> Vec<(String, String)> {
    let out = Command::new("/usr/bin/mdfind")
        .args([
            "-attr",
            "kMDItemCFBundleIdentifier",
            "kMDItemContentType == 'com.apple.application-bundle'",
        ])
        .output()
        .map(|o| o.stdout)
        .unwrap_or_default();
    String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|l| {
            let (path, id) = l.rsplit_once("kMDItemCFBundleIdentifier = ")?;
            Some((path.trim().to_owned(), id.to_owned()))
        })
        .collect()
}

/// A background program that is still there, such as a driver, although it has no app.
/// Helper tools do not count: apps put them there and often forget them.
fn works(s: &Startup) -> bool {
    !s.program.starts_with("/Library/PrivilegedHelperTools/") && Path::new(&s.program).exists()
}

/// Data whose app is no longer installed. A guess by id, so always careful.
pub fn orphans(all: &[App], home: &Path) -> Vec<Pick> {
    let vendor = |id: &str| {
        id.to_lowercase()
            .splitn(3, '.')
            .take(2)
            .collect::<Vec<_>>()
            .join(".")
    };
    let known: std::collections::HashSet<String> = all
        .iter()
        .map(|a| vendor(&a.id))
        .chain(spotlight().iter().map(|a| vendor(&a.1)))
        .chain(
            startup(home)
                .iter()
                .filter(|s| works(s))
                .map(|s| vendor(&s.label)),
        )
        .collect();
    let mut out = Vec::new();
    for e in roots(home).into_iter().flat_map(read) {
        let file = e.file_name().to_string_lossy().into_owned();
        let id = bare(&file);
        let looks_like_id = id.split('.').count() >= 3
            && [
                "com", "org", "net", "io", "app", "dev", "de", "co", "me", "us",
            ]
            .contains(&id.split('.').next().unwrap_or(""));
        if looks_like_id
            && !id.to_lowercase().starts_with("com.apple.")
            && !file.contains("com.apple.")
            && !known.contains(&vendor(id))
        {
            out.push(guess(e.path(), "Its app was not found on this Mac"));
        }
    }
    out
}

fn disabled(domain: &str) -> HashMap<String, bool> {
    let out = Command::new("/bin/launchctl")
        .args(["print-disabled", domain])
        .output()
        .map(|o| o.stdout)
        .unwrap_or_default();
    parse_disabled(&String::from_utf8_lossy(&out))
}

fn parse_disabled(text: &str) -> HashMap<String, bool> {
    text.lines()
        .filter_map(|l| {
            let (label, state) = l.trim().split_once("=>")?;
            Some((
                label.trim().trim_matches('"').to_owned(),
                matches!(state.trim(), "disabled" | "true"),
            ))
        })
        .collect()
}

fn gui() -> String {
    format!("gui/{}", unsafe { libc::getuid() })
}
pub fn startup(home: &Path) -> Vec<Startup> {
    let (user_off, system_off) = (disabled(&gui()), disabled("system"));
    let mut out = Vec::new();
    for (dir, system) in [
        (home.join("Library/LaunchAgents"), false),
        ("/Library/LaunchAgents".into(), false),
        ("/Library/LaunchDaemons".into(), true),
    ] {
        for path in std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
        {
            let Some(d) = plist::Value::from_file(&path)
                .ok()
                .and_then(|v| v.into_dictionary())
            else {
                continue;
            };
            let Some(label) = d
                .get("Label")
                .and_then(|v| v.as_string())
                .map(str::to_owned)
            else {
                continue;
            };
            let first = d
                .get("ProgramArguments")
                .and_then(|v| v.as_array())
                .and_then(|a| a.first());
            let program = d
                .get("Program")
                .or(first)
                .and_then(|v| v.as_string())
                .unwrap_or("Unknown program")
                .to_owned();
            let off = if system { &system_off } else { &user_off };
            out.push(Startup {
                enabled: !off.get(&label).copied().unwrap_or(false),
                label,
                program,
                path,
                system,
            });
        }
    }
    out.sort_by_key(|s| s.label.to_lowercase());
    out
}

/// Turns an item on or off from the next login. The file stays, so this can always be undone.
pub fn set_startup(s: &Startup, on: bool) -> Result<(), String> {
    if s.system {
        return Err(
            "This runs for all users. Change it in System Settings > General > Login Items.".into(),
        );
    }
    let out = Command::new("/bin/launchctl")
        .args([
            if on { "enable" } else { "disable" },
            &format!("{}/{}", gui(), s.label),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ownership_by_id() {
        for f in [
            "com.acme.draw",
            "com.acme.draw.plist",
            "com.acme.Draw.helper",
            "group.com.acme.draw",
            "ABCDE12345.com.acme.draw",
            "com.acme.draw.savedState",
        ] {
            assert!(owned(f, "com.acme.draw"), "{f}");
        }
        for f in [
            "com.acme.drawing",
            "com.acme",
            "com.acme.paint",
            "Draw",
            "xcom.acme.draw",
        ] {
            assert!(!owned(f, "com.acme.draw"), "{f}");
        }
    }

    #[test]
    fn uninstall_leaves_other_apps_alone() {
        let home = std::env::temp_dir().join(format!("alpona-apps-{}", std::process::id()));
        for f in [
            "Caches/com.acme.draw",
            "Caches/com.acme.draw.beta",
            "Caches/com.acme.paint",
            "Application Support/Draw",
            "Application Support/Paint",
            "Application Support/Acme/Draw",
            "Application Support/Acme/Paint",
            "Preferences/ByHost/com.acme.draw.0A1B.plist",
            "Logs/DiagnosticReports/Draw-2026-01-02.ips",
            "Logs/DiagnosticReports/Drawing-2026-01-02.ips",
            "Logs/DiagnosticReports/Draw Beta-2026-01-02.ips",
        ] {
            std::fs::create_dir_all(home.join("Library").join(f)).unwrap();
        }
        let app = |name: &str, id: &str| App {
            path: format!("/Applications/{name}.app").into(),
            name: name.into(),
            id: id.into(),
            version: String::new(),
            size: 0,
            remover: None,
        };
        let all = [
            app("Draw", "com.acme.draw"),
            app("Draw Beta", "com.acme.draw.beta"),
            app("Paint", "com.acme.paint"),
        ];
        let got = crate::apps::uninstall(&all[0], &all, &home);
        let names: Vec<_> = got
            .iter()
            .filter(|p| p.path.starts_with(&home))
            .map(|p| (p.path.file_name().unwrap().to_str().unwrap(), p.level))
            .collect();
        assert_eq!(names.len(), 5, "{names:?}");
        assert!(names.contains(&("com.acme.draw.0A1B.plist", Level::Safe)));
        assert!(names.contains(&("Draw-2026-01-02.ips", Level::Review)));
        // With Paint gone too, its data shows up as an orphan, and data of present apps does not.
        let left: Vec<_> = orphans(&all[..0], &home)
            .into_iter()
            .filter(|p| p.path.starts_with(&home))
            .collect();
        assert_eq!(left.len(), 4, "{left:?}");
        assert!(left.iter().all(|p| p.level == Level::Careful));
        assert!(
            !orphans(&all, &home)
                .iter()
                .any(|p| p.path.starts_with(&home))
        );
        assert!(
            names.contains(&("com.acme.draw", Level::Safe))
                && names.contains(&("Draw", Level::Careful))
        );
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn finds_png_in_icns() {
        let part = |kind: &[u8], body: &[u8]| {
            [kind, &(body.len() as u32 + 8).to_be_bytes(), body].concat()
        };
        let file = |parts: &[Vec<u8>]| [b"icns\0\0\0\0".to_vec(), parts.concat()].concat();
        let (small, big) = (b"\x89PNGsmall", b"\x89PNGbig");
        let f = file(&[
            part(b"ic09", big),
            part(b"it32", b"raw"),
            part(b"ic07", small),
        ]);
        assert_eq!(png_in_icns(&f).unwrap(), small);
        assert_eq!(png_in_icns(&file(&[part(b"ic07", b"jp2")])), None);
        // Broken lengths end the search instead of reading past the end or looping.
        assert_eq!(png_in_icns(b"icns\0\0\0\0ic07\0\0\0\0"), None);
        assert_eq!(png_in_icns(b"icns\0\0\0\0ic07\xff\xff\xff\xff"), None);
    }

    #[test]
    fn reads_launchctl() {
        let m =
            parse_disabled("disabled services = {\n\t\"a.b\" => disabled\n\t\"c.d\" => enabled\n}");
        assert!(m["a.b"] && !m["c.d"]);
    }
}
