//! Installed apps, what they leave behind, and what starts by itself.
use crate::clean::{Level, Pick};
use rayon::prelude::*;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone)]
pub struct App {
    pub path: PathBuf,
    pub name: String,
    pub id: String,
    pub version: String,
    pub size: u64,
}

fn info(app: &Path) -> Option<plist::Dictionary> {
    plist::Value::from_file(app.join("Contents/Info.plist"))
        .ok()?
        .into_dictionary()
}

/// The app's picture as PNG, about 128 pixels wide. `None` when it is not a plain icon file.
pub fn icon(app: &Path) -> Option<Vec<u8>> {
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
    "Logs",
    "Preferences",
    "Saved Application State",
    "WebKit",
];
const ROOT_DIRS: &[&str] = &[
    "Application Support",
    "Caches",
    "LaunchAgents",
    "LaunchDaemons",
    "Logs",
    "Preferences",
    "PrivilegedHelperTools",
];

fn stem(file: &str) -> &str {
    [".plist", ".savedState", ".binarycookies"]
        .iter()
        .find_map(|s| file.strip_suffix(s))
        .unwrap_or(file)
}

/// True when `file` belongs to bundle `id`: the id itself or a sub-id such as `id.helper`.
fn owned(file: &str, id: &str) -> bool {
    let (f, id) = (stem(file).to_lowercase(), id.to_lowercase());
    // Group containers put a team id or "group." in front.
    let f = f.strip_prefix("group.").unwrap_or(&f);
    let bare = match f.split_once('.') {
        Some((team, rest))
            if team.len() == 10 && team.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            rest
        }
        _ => f,
    };
    bare == id || bare.strip_prefix(&id).is_some_and(|r| r.starts_with('.'))
}

/// The app and its leftovers. A match by id is trusted; a match by name only is marked careful.
pub fn uninstall(app: &App, all: &[App], home: &Path) -> Vec<Pick> {
    let pick = |path, reason: &str, level| Pick {
        path,
        reason: reason.into(),
        level,
        keep: None,
    };
    let mut out = vec![pick(app.path.clone(), "The app", Level::Safe)];
    // Another installed app with the same or a longer id owns its own files.
    let others: Vec<&App> = all
        .iter()
        .filter(|o| o.path != app.path && (o.id.len() > app.id.len() || o.id == app.id))
        .collect();
    let roots = HOME_DIRS
        .iter()
        .map(|d| home.join("Library").join(d))
        .chain(ROOT_DIRS.iter().map(|d| Path::new("/Library").join(d)));
    for e in roots.flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()) {
        let file = e.file_name().to_string_lossy().into_owned();
        if owned(&file, &app.id) {
            if !others.iter().any(|o| owned(&file, &o.id)) {
                out.push(pick(e.path(), "Data of this app", Level::Safe));
            }
        } else if stem(&file) == app.name
            && !all.iter().any(|o| o.path != app.path && o.name == app.name)
        {
            out.push(pick(
                e.path(),
                "Same name as this app; check first",
                Level::Careful,
            ));
        }
    }
    out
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
    let known: Vec<String> = all.iter().map(|a| vendor(&a.id)).collect();
    let mut out = Vec::new();
    for dir in [
        "Application Support",
        "Containers",
        "HTTPStorages",
        "Saved Application State",
        "WebKit",
    ] {
        for e in std::fs::read_dir(home.join("Library").join(dir))
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = e.file_name().to_string_lossy().into_owned();
            let id = stem(&file);
            let looks_like_id = id.split('.').count() >= 3
                && [
                    "com", "org", "net", "io", "app", "dev", "de", "co", "me", "us",
                ]
                .contains(&id.split('.').next().unwrap_or(""));
            if looks_like_id && !id.starts_with("com.apple.") && !known.contains(&vendor(id)) {
                out.push(Pick {
                    path: e.path(),
                    reason: "Its app was not found on this Mac".into(),
                    level: Level::Careful,
                    keep: None,
                });
            }
        }
    }
    out
}

#[derive(Clone)]
pub struct Startup {
    pub label: String,
    pub program: String,
    pub path: PathBuf,
    pub enabled: bool,
    /// Runs for all users; changing it needs an administrator.
    pub system: bool,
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

#[cfg(unix)]
fn gui() -> String {
    format!("gui/{}", unsafe { libc::getuid() })
}
#[cfg(not(unix))]
fn gui() -> String {
    String::new()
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
        ] {
            std::fs::create_dir_all(home.join("Library").join(f)).unwrap();
        }
        let app = |name: &str, id: &str| App {
            path: format!("/Applications/{name}.app").into(),
            name: name.into(),
            id: id.into(),
            version: String::new(),
            size: 0,
        };
        let all = [
            app("Draw", "com.acme.draw"),
            app("Draw Beta", "com.acme.draw.beta"),
            app("Paint", "com.acme.paint"),
        ];
        let got = uninstall(&all[0], &all, &home);
        let names: Vec<_> = got
            .iter()
            .filter(|p| p.path.starts_with(&home))
            .map(|p| (p.path.file_name().unwrap().to_str().unwrap(), p.level))
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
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
