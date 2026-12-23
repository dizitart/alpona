//! Apps on Linux: launchers (.desktop files), traced to the package manager that owns them.
use super::{App, Remover, STANDARD, Startup, dot_folders, forgotten, guess, plain};
use crate::clean::{Level, Pick};
use rayon::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command,
};

/// The `[Desktop Entry]` part of a launcher, without translations.
fn entry(text: &str) -> HashMap<&str, &str> {
    text.lines()
        .skip_while(|l| l.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect()
}

/// The program a launcher starts, without `env`, variables and arguments.
fn program(exec: &str) -> &str {
    exec.split_whitespace()
        .map(|w| w.trim_matches('"'))
        .find(|w| *w != "env" && !w.contains('='))
        .unwrap_or("")
}

fn out(program: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

fn read(dir: impl AsRef<Path>) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
}

fn stem(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn words(s: &[&str]) -> Vec<String> {
    s.iter().map(|s| (*s).to_owned()).collect()
}

/// A name that is safe to hand to a package manager: never an option, path or pattern.
fn sane(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-._:".contains(c))
}

/// Which package owns a file, its version and installed size.
fn package(file: &Path) -> Option<(String, String, u64, Remover)> {
    let f = file.to_str()?;
    let admin = "/usr/bin/pkexec";
    if let Some(o) = out("/usr/bin/dpkg-query", &["-S", f]) {
        // "a, b: /path" when several packages share the file.
        let name = o
            .lines()
            .next()?
            .rsplit_once(": ")?
            .0
            .split(',')
            .next()?
            .to_owned();
        let info = out(
            "/usr/bin/dpkg-query",
            &["-W", "-f", "${Version}\t${Installed-Size}", &name],
        )?;
        let (version, kb) = info.split_once('\t')?;
        return sane(&name).then(|| {
            let r = Remover {
                preview: words(&["/usr/bin/apt-get", "-s", "purge", &name]),
                run: words(&[admin, "/usr/bin/apt-get", "-y", "purge", &name]),
            };
            (
                name.clone(),
                version.to_owned(),
                kb.parse::<u64>().unwrap_or(0) * 1024,
                r,
            )
        });
    }
    if let Some(o) = out(
        "/usr/bin/rpm",
        &["-qf", "--qf", "%{NAME}\t%{VERSION}\t%{SIZE}\n", f],
    ) {
        let mut parts = o.lines().next()?.split('\t');
        let (name, version, size) = (parts.next()?, parts.next()?, parts.next()?);
        let tool = ["/usr/bin/dnf", "/usr/bin/zypper"]
            .into_iter()
            .find(|t| Path::new(t).exists())?;
        let (preview, run): (&[&str], &[&str]) = if tool.ends_with("dnf") {
            (
                &[tool, "remove", "--assumeno", name],
                &[admin, tool, "-y", "remove", name],
            )
        } else {
            (
                &[tool, "-n", "remove", "--dry-run", name],
                &[admin, tool, "-n", "remove", name],
            )
        };
        let r = Remover {
            preview: words(preview),
            run: words(run),
        };
        return sane(name).then(|| {
            (
                name.to_owned(),
                version.to_owned(),
                size.parse().unwrap_or(0),
                r,
            )
        });
    }
    let o = out("/usr/bin/pacman", &["-Qo", f])?; // "... is owned by name version"
    let (name, version) = o.rsplit_once(" owned by ")?.1.split_once(' ')?;
    sane(name).then(|| {
        let r = Remover {
            preview: words(&["/usr/bin/pacman", "-Rnsp", name]),
            run: words(&[admin, "/usr/bin/pacman", "-Rns", "--noconfirm", name]),
        };
        (name.to_owned(), version.to_owned(), 0, r)
    })
}

/// Apps with a launcher that a package manager can remove, largest first.
pub fn installed(home: &Path) -> Vec<App> {
    let mut files: Vec<PathBuf> = read("/usr/share/applications")
        .chain(read("/var/lib/flatpak/exports/share/applications"))
        .chain(read(
            home.join(".local/share/flatpak/exports/share/applications"),
        ))
        .chain(read("/var/lib/snapd/desktop/applications"))
        .filter(|p| p.extension().is_some_and(|x| x == "desktop"))
        .collect();
    files.sort();
    let found: Vec<App> = files
        .into_par_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            let e = entry(&text);
            if e.get("NoDisplay") == Some(&"true") || e.get("Type") != Some(&"Application") {
                return None;
            }
            let name = (*e.get("Name")?).to_owned();
            let file = stem(&path);
            let (id, version, size, remover) = if path.to_string_lossy().contains("/flatpak/") {
                let scope = if path.starts_with(home) {
                    "--user"
                } else {
                    "--system"
                };
                let id = e.get("X-Flatpak").copied().unwrap_or(&file).to_owned();
                let info = out("/usr/bin/flatpak", &["info", scope, &id]).unwrap_or_default();
                let field = |k: &str| {
                    info.lines()
                        .find_map(|l| l.trim().strip_prefix(k))
                        .unwrap_or("")
                        .trim()
                        .to_owned()
                };
                let r = Remover {
                    preview: vec![],
                    run: words(&[
                        "/usr/bin/flatpak",
                        "uninstall",
                        scope,
                        "-y",
                        "--noninteractive",
                        &id,
                    ]),
                };
                (id, field("Version:"), size_of(&field("Installed:")), r)
            } else if path.starts_with("/var/lib/snapd") {
                let id = e
                    .get("X-SnapInstanceName")
                    .copied()
                    .or(file.split_once('_').map(|x| x.0))?
                    .to_owned();
                let r = Remover {
                    preview: vec![],
                    run: words(&["/usr/bin/snap", "remove", "--purge", &id]),
                };
                let info = out("/usr/bin/snap", &["list", &id]).unwrap_or_default();
                let mut row = info.lines().nth(1).unwrap_or("").split_whitespace().skip(1);
                let (version, revision) = (row.next().unwrap_or(""), row.next().unwrap_or(""));
                let file = format!("/var/lib/snapd/snaps/{id}_{revision}.snap");
                let size = std::fs::metadata(file).map_or(0, |m| m.len());
                (id, version.to_owned(), size, r)
            } else {
                package(&path)?
            };
            sane(&id).then_some(App {
                path,
                name,
                id,
                version,
                size,
                remover: Some(remover),
            })
        })
        .collect();
    // One package can have several launchers; the shortest name is the app itself.
    let mut apps: Vec<App> = Vec::new();
    for a in found {
        match apps
            .iter_mut()
            .find(|b| b.id == a.id && b.remover == a.remover)
        {
            Some(b) if a.name.len() < b.name.len() => *b = a,
            Some(_) => {}
            None => apps.push(a),
        }
    }
    apps.sort_by_key(|a| std::cmp::Reverse(a.size));
    apps
}

/// "331.2 MB" as Flatpak writes it.
fn size_of(s: &str) -> u64 {
    let mut p = s.split_whitespace();
    let n: f64 = p.next().and_then(|n| n.parse().ok()).unwrap_or(0.);
    let unit = match p.next().unwrap_or("").to_lowercase().as_str() {
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        _ => 1.,
    };
    (n * unit) as u64
}

/// The app's icon, as PNG or SVG.
pub fn icon(launcher: &Path) -> Option<Vec<u8>> {
    let text = std::fs::read_to_string(launcher).ok()?;
    let name = *entry(&text).get("Icon")?;
    if name.starts_with('/') {
        return if name.ends_with(".png") || name.ends_with(".svg") {
            std::fs::read(name).ok()
        } else {
            None
        };
    }
    if name.contains('/') {
        return None;
    }
    let mut roots = vec![PathBuf::from("/usr/share")];
    roots.extend(launcher.parent().and_then(Path::parent).map(Path::to_owned));
    roots
        .iter()
        .flat_map(|r| {
            ["128x128", "256x256", "64x64", "512x512", "48x48"]
                .map(|s| r.join(format!("icons/hicolor/{s}/apps/{name}.png")))
                .into_iter()
                .chain([
                    r.join(format!("icons/hicolor/scalable/apps/{name}.svg")),
                    r.join(format!("pixmaps/{name}.png")),
                    r.join(format!("pixmaps/{name}.svg")),
                ])
        })
        .find_map(|p| std::fs::read(p).ok())
}

/// The names under which an app may keep its files.
fn names(app: &App) -> Vec<String> {
    let mut v = vec![app.name.clone(), app.id.clone(), stem(&app.path)];
    if let Ok(t) = std::fs::read_to_string(&app.path)
        && let Some(x) = entry(&t).get("Exec")
    {
        v.push(stem(Path::new(program(x))));
    }
    // org.gnome.Maps also uses "Maps"-like names only by chance, so ids are not split.
    v.retain(|n| !["flatpak", "snap", "bash", "sh", "python3", "java"].contains(&n.as_str()));
    v
}

pub fn aliases(app: &App) -> Vec<String> {
    names(app).iter().map(|n| plain(n)).collect()
}

pub fn present(all: &[App], home: &Path) -> Option<HashSet<String>> {
    let mut v = known(all);
    if v.is_empty() {
        return None;
    }
    for d in [".local/bin", ".cargo/bin", "bin", "go/bin", "Applications"] {
        v.extend(read(home.join(d)).map(|p| plain(&stem(&p))));
    }
    v.extend(all.iter().flat_map(aliases));
    v.remove("");
    Some(v)
}

/// What an app leaves behind. Sandboxed apps have a folder of their own; the rest goes by name.
pub fn leftovers(app: &App, all: &[App], home: &Path, _gone: bool) -> Vec<Pick> {
    let mut out: Vec<Pick> = [
        home.join(".var/app").join(&app.id),
        home.join("snap").join(&app.id),
    ]
    .into_iter()
    .filter(|p| p.is_dir())
    .map(|path| Pick {
        path,
        reason: "Data of this app".into(),
        level: Level::Safe,
        keep: None,
    })
    .collect();
    let taken: HashSet<String> = all
        .iter()
        .filter(|o| o.id != app.id)
        .flat_map(|o| [plain(&o.name), plain(&o.id)])
        .collect();
    let mine = names(app);
    let mine: Vec<&str> = mine
        .iter()
        .map(String::as_str)
        .filter(|n| !taken.contains(&plain(n)))
        .collect();
    out.extend(
        dot_folders(home, &mine)
            .into_iter()
            .map(|p| guess(p, "Same name as this app; check first")),
    );
    out
}

/// Data of apps that are gone: certain for sandboxed apps, a guess for the rest.
pub fn orphans(all: &[App], home: &Path) -> Vec<Pick> {
    let mut found = Vec::new();
    let mut sandbox = |dir: &str, list: Option<String>| {
        // Without a list from the tool itself nothing can be called removed.
        let Some(list) = list else { return };
        let ids: HashSet<&str> = list.split_whitespace().collect();
        for p in read(home.join(dir)).filter(|p| p.is_dir()) {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if !name.starts_with('.') && !ids.contains(name.as_str()) {
                found.push(guess(p, "Its app is no longer installed"));
            }
        }
    };
    sandbox(
        ".var/app",
        out("/usr/bin/flatpak", &["list", "--columns=application"]),
    );
    sandbox("snap", out("/usr/bin/snap", &["list"]));
    // Autostart entries and launchers whose program is gone.
    for p in
        read(home.join(".config/autostart")).chain(read(home.join(".local/share/applications")))
    {
        if let Ok(t) = std::fs::read_to_string(&p)
            && let Some(x) = entry(&t).get("Exec").map(|x| program(x))
            && x.starts_with('/')
            && !Path::new(x).exists()
        {
            found.push(guess(p, "Starts a program that is gone"));
        }
    }
    let known = known(all);
    if !known.is_empty() {
        for d in [".config", ".cache", ".local/share", ".local/state"] {
            found.extend(
                forgotten(&home.join(d), &known, STANDARD)
                    .into_iter()
                    .map(|p| guess(p, "Old, and no installed program has this name")),
            );
        }
    }
    found
}

/// Every package, launcher and command on this system.
fn known(all: &[App]) -> HashSet<String> {
    let mut v: HashSet<String> = all
        .iter()
        .flat_map(|a| [plain(&a.name), plain(&a.id)])
        .collect();
    let packages = out("/usr/bin/dpkg-query", &["-W", "-f", "${Package}\n"])
        .or_else(|| out("/usr/bin/rpm", &["-qa", "--qf", "%{NAME}\n"]))
        .or_else(|| out("/usr/bin/pacman", &["-Qq"]));
    let Some(packages) = packages else {
        return HashSet::new();
    };
    v.extend(packages.lines().map(plain));
    let path = std::env::var_os("PATH").unwrap_or_default();
    v.extend(
        std::env::split_paths(&path)
            .flat_map(read)
            .map(|p| plain(&stem(&p))),
    );
    v.extend(read("/usr/share/applications").map(|p| plain(&stem(&p))));
    v
}

/// Autostart entries; one in the home folder replaces the system one with the same file name.
pub fn startup(home: &Path) -> Vec<Startup> {
    let mut v: Vec<Startup> = Vec::new();
    for dir in [home.join(".config/autostart"), "/etc/xdg/autostart".into()] {
        for path in read(dir).filter(|p| p.extension().is_some_and(|x| x == "desktop")) {
            if v.iter().any(|s| s.path.file_name() == path.file_name()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let e = entry(&text);
            v.push(Startup {
                label: e
                    .get("Name")
                    .map_or_else(|| stem(&path), |n| (*n).to_owned()),
                program: e.get("Exec").map_or("Unknown program", |x| *x).to_owned(),
                enabled: e.get("Hidden") != Some(&"true")
                    && e.get("X-GNOME-Autostart-enabled") != Some(&"false"),
                path,
                system: false,
            });
        }
    }
    v.sort_by_key(|s| s.label.to_lowercase());
    v
}

/// The launcher text with it switched on or off. Everything else in it stays.
fn switched(text: &str, on: bool) -> String {
    let mut out = String::new();
    for l in text.lines() {
        let key = l.split('=').next().unwrap_or("").trim();
        if key != "Hidden" && key != "X-GNOME-Autostart-enabled" {
            out += l;
            out.push('\n');
        }
        if l.trim() == "[Desktop Entry]" && !on {
            out += "Hidden=true\n";
        }
    }
    out
}

/// Writes a copy into the home folder, so a system entry is never changed.
pub fn set_startup(s: &Startup, on: bool) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let dir = crate::home().join(".config/autostart");
    let text = std::fs::read_to_string(&s.path).map_err(e)?;
    std::fs::create_dir_all(&dir).map_err(e)?;
    let to = dir.join(s.path.file_name().ok_or("The entry has no name")?);
    std::fs::write(to, switched(&text, on)).map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "#x\n[Desktop Entry]\nName=Draw\nName[de]=Malen\nExec=env A=1 \"/opt/draw/bin/draw\" %U\nType=Application\n[Desktop Action new]\nName=New\n";

    #[test]
    fn reads_launchers() {
        let e = entry(TEXT);
        assert_eq!(e["Name"], "Draw");
        assert_eq!(program(e["Exec"]), "/opt/draw/bin/draw");
        let off = switched(TEXT, false);
        assert_eq!(entry(&off)["Hidden"], "true");
        assert_eq!(switched(&off, true), TEXT);
        assert_eq!(size_of("331.5 MB"), 331_500_000);
        assert!(sane("libfoo-2.0+x") && !sane("-y") && !sane("a b") && !sane("../a") && !sane(""));
    }

    #[test]
    fn leftovers_leave_other_apps_alone() {
        let home = std::env::temp_dir().join(format!("alpona-apps-{}", std::process::id()));
        for f in [
            ".var/app/org.acme.Draw",
            ".var/app/org.acme.Paint",
            ".config/draw",
            ".config/drawing",
            ".config/paint",
            ".cache/Draw",
            ".draw",
            "draw",
        ] {
            std::fs::create_dir_all(home.join(f)).unwrap();
        }
        let app = |name: &str, id: &str| App {
            path: format!("/x/{id}.desktop").into(),
            name: name.into(),
            id: id.into(),
            version: String::new(),
            size: 0,
            remover: None,
        };
        let all = [app("Draw", "org.acme.Draw"), app("Paint", "org.acme.Paint")];
        let got: HashSet<_> = leftovers(&all[0], &all, &home, true)
            .into_iter()
            .map(|p| {
                (
                    p.path.strip_prefix(&home).unwrap().to_owned(),
                    p.level == Level::Safe,
                )
            })
            .collect();
        let want = [
            (".var/app/org.acme.Draw", true),
            (".config/draw", false),
            (".cache/Draw", false),
            (".draw", false),
        ];
        assert_eq!(got, want.map(|(p, s)| (PathBuf::from(p), s)).into());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn forgotten_needs_age_and_an_unknown_name() {
        let home = std::env::temp_dir().join(format!("alpona-old-{}", std::process::id()));
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(400 * 86400);
        for f in ["gone", "gone-new", "firefox-data", "dconf"] {
            std::fs::create_dir_all(home.join(f)).unwrap();
            std::fs::write(home.join(f).join("x"), "x").unwrap();
            if f != "gone-new" {
                for p in [home.join(f).join("x"), home.join(f)] {
                    std::fs::File::open(p).unwrap().set_modified(old).unwrap();
                }
            }
        }
        let known = ["firefox".to_owned()].into();
        assert_eq!(forgotten(&home, &known, &["dconf"]), [home.join("gone")]);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
