//! Apps on Windows: the list behind "Installed apps", removed by their own uninstallers.
use super::{App, Remover, Startup, forgotten, guess, plain};
use crate::clean::Pick;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE, Type};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// Programs with an uninstaller, largest first.
pub fn installed(_home: &Path) -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    for (root, path) in [
        (LOCAL_MACHINE, UNINSTALL),
        (LOCAL_MACHINE, UNINSTALL32),
        (CURRENT_USER, UNINSTALL),
    ] {
        let Ok(list) = root.open(path) else { continue };
        for id in list.keys().into_iter().flatten() {
            let Some(a) = list.open(&id).ok().and_then(|k| read(&k, id)) else {
                continue;
            };
            if !apps
                .iter()
                .any(|b| b.name == a.name && b.version == a.version)
            {
                apps.push(a);
            }
        }
    }
    apps.sort_by_key(|a| std::cmp::Reverse(a.size));
    apps
}

fn read(k: &Key, id: String) -> Option<App> {
    let s = |n: &str| k.get_string(n).unwrap_or_default().trim().to_owned();
    // Parts of Windows and updates of other programs are not apps of their own.
    if k.get_u32("SystemComponent").unwrap_or(0) == 1 || !s("ParentKeyName").is_empty() {
        return None;
    }
    let (name, run) = (s("DisplayName"), s("UninstallString"));
    if name.is_empty() || run.is_empty() {
        return None;
    }
    Some(App {
        path: PathBuf::from(s("InstallLocation").trim_matches('"')),
        version: s("DisplayVersion"),
        size: k.get_u32("EstimatedSize").unwrap_or(0) as u64 * 1024,
        remover: Some(Remover {
            preview: vec![],
            run: split(&run),
        }),
        name,
        id,
    })
}

/// Splits an uninstall command. Paths with spaces are often not quoted, so the `.exe` decides.
fn split(command: &str) -> Vec<String> {
    let c = command.trim();
    let (program, rest) = if let Some(r) = c.strip_prefix('"') {
        r.split_once('"').unwrap_or((r, ""))
    } else if let Some(at) = c.to_ascii_lowercase().find(".exe") {
        c.split_at(at + 4)
    } else {
        c.split_once(' ').unwrap_or((c, ""))
    };
    // Windows Installer writes /I (change) for many products; /X removes.
    let rest = if program.to_ascii_lowercase().contains("msiexec") {
        rest.replace("/I{", "/X{").replace("/i{", "/X{")
    } else {
        rest.to_owned()
    };
    [program.to_owned(), rest.trim().to_owned()].into()
}

/// The app's icon as BMP. Icons sit inside programs, and the uninstall entry says in which.
pub fn icon(app: &App) -> Option<Vec<u8>> {
    let noted = |root: &Key, path: String, value: &str| {
        let (file, index) = icon_place(&root.open(path).ok()?.get_string(value).ok()?);
        crate::win::icon(&file, index)
    };
    [
        (LOCAL_MACHINE, UNINSTALL),
        (LOCAL_MACHINE, UNINSTALL32),
        (CURRENT_USER, UNINSTALL),
    ]
    .into_iter()
    .find_map(|(root, path)| noted(root, format!("{path}\\{}", app.id), "DisplayIcon"))
    // Windows Installer keeps its own list.
    .or_else(|| {
        let path = format!(r"Software\Classes\Installer\Products\{}", packed(&app.id)?);
        noted(LOCAL_MACHINE, path, "ProductIcon")
    })
    // No note: a program with the app's name, in the app's folder.
    .or_else(|| {
        let mine = names(&app.name);
        let hit = |p: &Path| mine.contains(&plain(&name_of(p)));
        let mut dirs = vec![app.path.clone()];
        dirs.extend(
            program_dirs(&crate::home())
                .iter()
                .flat_map(|d| list(d))
                .filter(|p| hit(p)),
        );
        dirs.iter()
            .filter(|d| d.is_absolute())
            .flat_map(|d| list(d))
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
            .find(|p| hit(&p.with_extension("")))
            .and_then(|p| crate::win::icon(&p, 0))
    })
}

/// Splits `"C:\a b.exe",1` into the file and the number of the icon in it.
fn icon_place(note: &str) -> (PathBuf, i32) {
    let note = note.trim();
    let (file, index) = note
        .rsplit_once(',')
        .and_then(|(f, i)| Some((f, i.trim().parse().ok()?)))
        .unwrap_or((note, 0));
    let mut file = file.trim().trim_matches('"').to_owned();
    // As in %ProgramFiles%\App\app.exe.
    if let Some((var, rest)) = file.strip_prefix('%').and_then(|f| f.split_once('%'))
        && let Ok(v) = std::env::var(var)
    {
        file = v + rest;
    }
    (file.into(), index)
}

/// Windows Installer writes `{12345678-9ABC-...}` with the first three groups backwards and the rest in swapped pairs.
fn packed(id: &str) -> Option<String> {
    let id = id.strip_prefix('{')?.strip_suffix('}')?;
    let hex: Vec<char> = id.chars().filter(|&c| c != '-').collect();
    if id.len() != 36 || hex.len() != 32 || !hex.iter().all(char::is_ascii_hexdigit) {
        return None;
    }
    let (mut out, mut at) = (String::new(), 0);
    for n in [8, 4, 4].into_iter().chain([2; 8]) {
        out.extend(hex[at..at + n].iter().rev());
        at += n;
    }
    Some(out)
}

pub fn aliases(app: &App) -> Vec<String> {
    let mut v = names(&app.name);
    v.push(plain(&app.id));
    v
}

pub fn present(all: &[App], home: &Path) -> Option<HashSet<String>> {
    let mut v = present_names(all, home);
    v.extend(all.iter().flat_map(aliases));
    v.extend(
        program_dirs(home)
            .iter()
            .flat_map(|d| list(d))
            .map(|p| plain(&name_of(&p))),
    );
    v.remove("");
    Some(v)
}

/// Names a program may use for its folders: "Draw 2.1 (x64)" also counts as "Draw".
fn names(app: &str) -> Vec<String> {
    // The first word is always part of the name, as in "7-Zip 24.08 (x64)".
    let upto = |ends: &[char]| {
        let words = app.split(ends).enumerate();
        words
            .take_while(|(i, w)| {
                *i == 0 || !w.starts_with(|c: char| c.is_ascii_digit() || c == '(')
            })
            .map(|(_, w)| plain(w))
            .collect::<String>()
    };
    let mut v = vec![plain(app), upto(&[' ']), upto(&[' ', '-'])];
    v.retain(|n| n.len() > 2);
    v.dedup();
    v
}

fn data_dirs(home: &Path) -> Vec<PathBuf> {
    ["AppData/Local", "AppData/Roaming", "AppData/LocalLow"]
        .iter()
        .map(|d| home.join(d))
        .chain(std::env::var_os("ProgramData").map(PathBuf::from))
        .collect()
}

fn program_dirs(home: &Path) -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .chain([home.join("AppData/Local/Programs")])
        .collect()
}

fn menus(home: &Path) -> Vec<PathBuf> {
    const MENU: &str = "Microsoft/Windows/Start Menu/Programs";
    [
        home.join("AppData/Roaming").join(MENU),
        home.join("Desktop"),
    ]
    .into_iter()
    .chain(std::env::var_os("ProgramData").map(|p| Path::new(&p).join(MENU)))
    .collect()
}

fn list(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// What an app leaves behind. Windows has no ids to match by, so everything here needs a look.
pub fn leftovers(app: &App, all: &[App], home: &Path, gone: bool) -> Vec<Pick> {
    let taken: HashSet<String> = all
        .iter()
        .filter(|o| o.id != app.id && o.name != app.name)
        .flat_map(|o| names(&o.name))
        .collect();
    let mine: Vec<String> = names(&app.name)
        .into_iter()
        .filter(|n| !taken.contains(n))
        .collect();
    let hit = |p: &Path| mine.contains(&plain(&name_of(p)));
    let mut out = Vec::new();
    let mut dirs = data_dirs(home);
    // While the program is installed, its own folder is the uninstaller's business.
    if gone {
        dirs.extend(program_dirs(home));
        for p in menus(home).iter().flat_map(|d| list(d)) {
            if mine.contains(&plain(&name_of(&p.with_extension("")))) {
                out.push(guess(p, "Shortcut of this app"));
            }
        }
        let shared = all.iter().any(|o| {
            o.id != app.id && !o.path.as_os_str().is_empty() && o.path.starts_with(&app.path)
        });
        if app.path.is_dir() && !shared {
            out.push(guess(app.path.clone(), "Its install folder"));
        }
    }
    for p in dirs.iter().flat_map(|d| list(d)).filter(|p| p.is_dir()) {
        if hit(&p) {
            out.push(guess(p, "Same name as this app; check first"));
        } else if !["Microsoft", "Packages", "Programs", "Temp"].contains(&name_of(&p).as_str()) {
            // Maker\App, as in Mozilla\Firefox, and Google\Chrome for "Google Chrome".
            for sub in list(&p).filter(|s| s.is_dir()) {
                if hit(&sub) || mine.contains(&plain(&format!("{}{}", name_of(&p), name_of(&sub))))
                {
                    out.push(guess(sub, "Same name as this app; check first"));
                }
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// Names of everything installed, running or in the Start menu.
fn present_names(all: &[App], home: &Path) -> HashSet<String> {
    let mut known: HashSet<String> = all.iter().flat_map(|a| names(&a.name)).collect();
    known.extend(["windows", "microsoft", "intel", "nvidia", "amd", "realtek"].map(str::to_owned));
    known.extend(crate::system::Running::now().names().map(plain));
    // Programs that were only unpacked have no uninstaller, but their shortcuts show them.
    for d in menus(home) {
        known.extend(list(&d).map(|p| plain(&name_of(&p.with_extension("")))));
    }
    known
}

/// Folders of apps that seem to be gone. A guess by name and age, so always careful.
pub fn orphans(all: &[App], home: &Path) -> Vec<Pick> {
    const SKIP: &[&str] = &[
        "Microsoft",
        "Packages",
        "Programs",
        "Temp",
        "Package Cache",
        "ConnectedDevicesPlatform",
        "D3DSCache",
        "Comms",
        "PlaceholderTileLogoFolder",
        "PeerDistRepub",
        "VirtualStore",
        "Publishers",
        "CrashDumps",
        "Alpona",
        "USOShared",
        "USOPrivate",
        "regid.1991-06.com.microsoft",
        "SoftwareDistribution",
        "ssh",
        "Common Files",
        "WindowsApps",
        "ModifiableWindowsApps",
        "Internet Explorer",
        "Reference Assemblies",
        "MSBuild",
        "dotnet",
        "Uninstall Information",
    ];
    let known = present_names(all, home);
    data_dirs(home)
        .iter()
        .chain(&program_dirs(home))
        .flat_map(|d| forgotten(d, &known, SKIP))
        .filter(|p| !of_windows(p))
        .map(|p| guess(p, "Old, and no installed program has this name"))
        .collect()
}

/// "Windows Mail", "Microsoft SDKs" and the like come with Windows or with Microsoft's own installers.
fn of_windows(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    name.starts_with("windows") || name.starts_with("microsoft")
}

/// Windows notes a switched-off entry with an odd first byte. No note means on.
fn approved(value: Option<&[u8]>) -> bool {
    value.and_then(|v| v.first()).is_none_or(|b| b & 1 == 0)
}

pub fn startup(home: &Path) -> Vec<Startup> {
    let mut out = Vec::new();
    let state = |root: &Key, list: &str, name: &str| {
        let v = root
            .open(format!("{APPROVED}\\{list}"))
            .and_then(|k| k.get_value(name))
            .ok();
        approved(v.as_deref())
    };
    for (root, system) in [(CURRENT_USER, false), (LOCAL_MACHINE, true)] {
        let Ok(k) = root.open(RUN) else { continue };
        for (name, _) in k.values().into_iter().flatten() {
            out.push(Startup {
                program: k.get_string(&name).unwrap_or_default(),
                enabled: state(root, "Run", &name),
                path: PathBuf::from("Run").join(&name),
                label: name,
                system,
            });
        }
    }
    let folder = home.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup");
    for path in list(&folder).filter(|p| name_of(p) != "desktop.ini") {
        out.push(Startup {
            label: name_of(&path.with_extension("")),
            program: path.display().to_string(),
            enabled: state(CURRENT_USER, "StartupFolder", &name_of(&path)),
            path: PathBuf::from("StartupFolder").join(name_of(&path)),
            system: false,
        });
    }
    out.sort_by_key(|s| s.label.to_lowercase());
    out
}

/// Writes the same note as Task Manager. The entry itself stays, so this can always be undone.
pub fn set_startup(s: &Startup, on: bool) -> Result<(), String> {
    if s.system {
        return Err("This runs for all users. Change it in Task Manager > Startup apps.".into());
    }
    let mut parts = s.path.iter().map(|p| p.to_string_lossy());
    let (list, name) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    let mut note = [0u8; 12];
    note[0] = if on { 2 } else { 3 };
    CURRENT_USER
        .create(format!("{APPROVED}\\{list}"))
        .and_then(|k| k.set_bytes(name, Type::Bytes, &note))
        .map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_commands() {
        for (c, program, args) in [
            (
                r#""C:\Program Files\A b\un.exe" /S x"#,
                r"C:\Program Files\A b\un.exe",
                "/S x",
            ),
            (
                r"C:\Program Files\A b\un.exe /S",
                r"C:\Program Files\A b\un.exe",
                "/S",
            ),
            ("MsiExec.exe /I{12-34}", "MsiExec.exe", "/X{12-34}"),
        ] {
            assert_eq!(split(c), [program, args], "{c}");
        }
        assert_eq!(names("Draw 2.1 (x64)"), ["draw21x64", "draw"]);
        assert!(approved(None) && approved(Some(&[2, 0])) && !approved(Some(&[3, 0])));
    }

    #[test]
    fn icons() {
        for (note, file, index) in [
            (r#""C:\a, b\x.exe",1"#, r"C:\a, b\x.exe", 1),
            (r"C:\a\x.exe,-101", r"C:\a\x.exe", -101),
            (r"C:\a, b\x.ico", r"C:\a, b\x.ico", 0),
        ] {
            assert_eq!(icon_place(note), (file.into(), index), "{note}");
        }
        assert!(icon_place(r"%SystemRoot%\explorer.exe").0.is_file());
        assert_eq!(
            packed("{72DA9724-8BC0-4F73-9732-84F15DCAAECB}").unwrap(),
            "4279AD270CB837F47923481FD5ACEABC"
        );
        assert_eq!(packed("Git_is1"), None);

        let b = crate::win::icon(&icon_place(r"%SystemRoot%\explorer.exe").0, 0).unwrap();
        let alpha: Vec<u8> = b[122..].chunks(4).map(|p| p[3]).collect();
        assert!(b.starts_with(b"BM") && alpha.contains(&0) && alpha.contains(&255));
        assert!(crate::win::icon(Path::new(r"C:\no such.exe"), 0).is_none());
    }

    #[test]
    fn leftovers_leave_other_apps_alone() {
        let home = std::env::temp_dir().join(format!("alpona-apps-{}", std::process::id()));
        for f in [
            "AppData/Local/Draw",
            "AppData/Local/Drawing",
            "AppData/Roaming/Acme/Draw",
            "AppData/Roaming/Acme/Paint",
            "AppData/Local/Programs/Draw",
            "Documents/Draw",
        ] {
            std::fs::create_dir_all(home.join(f)).unwrap();
        }
        let app = |name: &str| App {
            path: PathBuf::new(),
            name: name.into(),
            id: name.into(),
            version: String::new(),
            size: 0,
            remover: None,
        };
        let all = [app("Draw 2.1"), app("Paint")];
        let get = |gone| -> Vec<PathBuf> {
            leftovers(&all[0], &all, &home, gone)
                .into_iter()
                .filter(|p| p.path.starts_with(&home))
                .map(|p| p.path)
                .collect()
        };
        assert_eq!(
            get(false),
            [
                home.join("AppData/Local/Draw"),
                home.join("AppData/Roaming/Acme/Draw")
            ]
        );
        assert_eq!(get(true).len(), 3);
        assert!(of_windows(Path::new("C:/Program Files/Windows Mail")));
        assert!(!of_windows(Path::new("C:/Program Files/Draw")));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
