//! Installed apps, what they leave behind, and what starts by itself.
use crate::clean::{Level, Pick};
use std::path::{Path, PathBuf};

#[cfg_attr(target_os = "macos", path = "apps/mac.rs")]
#[cfg_attr(target_os = "windows", path = "apps/windows.rs")]
#[cfg_attr(
    not(any(target_os = "macos", target_os = "windows")),
    path = "apps/linux.rs"
)]
mod os;
#[cfg(target_os = "macos")]
pub use os::bundle_id;
pub use os::{icon, installed, set_startup, startup};
mod known;

#[derive(Clone)]
pub struct App {
    /// The app itself on macOS; elsewhere the folder or launcher it was found by.
    pub path: PathBuf,
    pub name: String,
    pub id: String,
    pub version: String,
    pub size: u64,
    /// `None` on macOS, where an app is removed by moving its bundle.
    pub remover: Option<Remover>,
}

/// The system's own way to remove an app. Alpona never deletes installed programs file by file.
#[derive(Clone, Debug, PartialEq)]
pub struct Remover {
    /// Says what would go and changes nothing. Empty when the system cannot tell.
    pub preview: Vec<String>,
    pub run: Vec<String>,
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

impl Startup {
    /// The app the program sits in, where the path names one; else the label.
    pub fn name(&self) -> &str {
        self.program
            .split('/')
            .find_map(|part| part.strip_suffix(".app"))
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.label)
    }
}

fn guess(path: PathBuf, why: &str) -> Pick {
    Pick {
        path,
        reason: why.into(),
        level: Level::Careful,
        keep: None,
    }
}

/// What removing an app takes: the app itself on macOS, where it is a file like any other, and its data.
pub fn uninstall(app: &App, all: &[App], home: &Path) -> Vec<Pick> {
    let mut out = Vec::new();
    if cfg!(target_os = "macos") {
        out.push(Pick {
            path: app.path.clone(),
            reason: "The app".into(),
            level: Level::Safe,
            keep: None,
        });
    }
    out.extend(leftovers(app, all, home, false));
    out
}

/// Everything an app leaves behind: matched by id or name, listed in the table of known files, or temporary.
pub fn leftovers(app: &App, all: &[App], home: &Path, gone: bool) -> Vec<Pick> {
    let mut out = os::leftovers(app, all, home, gone);
    let mine = os::aliases(app);
    let shared: Vec<PathBuf> = all
        .iter()
        .filter(|o| o.path != app.path || o.id != app.id)
        .flat_map(|o| known::files(&os::aliases(o), home))
        .collect();
    for path in known::files(&mine, home) {
        // Another installed app uses this, or something in it.
        if shared
            .iter()
            .any(|s| s.starts_with(&path) || path.starts_with(s))
        {
            continue;
        }
        match out.iter_mut().find(|p| p.path == path) {
            Some(p) if p.level == Level::Careful => {
                (p.reason, p.level) = ("Known file of this app".into(), Level::Review)
            }
            Some(_) => {}
            None => out.push(Pick {
                path,
                reason: "Known file of this app".into(),
                level: Level::Review,
                keep: None,
            }),
        }
    }
    let taken: Vec<String> = all
        .iter()
        .filter(|o| o.id != app.id)
        .flat_map(os::aliases)
        .collect();
    let own: Vec<String> = mine.into_iter().filter(|m| !taken.contains(m)).collect();
    out.extend(temporary(&own, home).into_iter().map(|path| Pick {
        path,
        reason: "Temporary file of this app".into(),
        level: Level::Review,
        keep: None,
    }));
    tidy(out)
}

/// Files of apps that are gone. All of it is a guess, so none of it is ever ticked by itself.
pub fn orphans(all: &[App], home: &Path) -> Vec<Pick> {
    let Some(here) = os::present(all, home) else {
        return Vec::new(); // without a list of what is installed nothing can be called gone
    };
    let mut out = os::orphans(all, home);
    let old = crate::now() - 180 * 86400;
    let live: Vec<PathBuf> = known::files(&here.iter().cloned().collect::<Vec<_>>(), home);
    for (name, path) in known::gone(&here, home) {
        if live
            .iter()
            .any(|s| s.starts_with(&path) || path.starts_with(s))
        {
            continue;
        }
        // Commands and unpacked programs are not in any list of apps, so their files must also be old.
        let sure = cfg!(target_os = "macos") && !path.starts_with(home.join(".config")) && {
            let below = path.strip_prefix(home).unwrap_or(&path);
            !below.to_string_lossy().starts_with('.')
        };
        if !sure && !crate::clean::measure(&path).is_ok_and(|m| !m.partial && m.newest < old) {
            continue;
        }
        let why = format!("Left by {name}, which was not found");
        match out.iter_mut().find(|p| p.path == path) {
            Some(p) => p.reason = why,
            None => out.push(guess(path, &why)),
        }
    }
    tidy(out)
}

/// Each path once, and nothing that lies inside another item: it goes with it.
fn tidy(mut v: Vec<Pick>) -> Vec<Pick> {
    let mut seen = std::collections::HashSet::new();
    v.retain(|p| seen.insert(p.path.clone()));
    v.retain(|p| !p.path.ancestors().skip(1).any(|a| seen.contains(a)));
    v
}

/// Things in the folders for temporary files and crash dumps that carry one of these names.
fn temporary(names: &[String], home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![std::env::temp_dir()];
    if cfg!(windows) {
        dirs.push(home.join("AppData/Local/CrashDumps"));
    } else if cfg!(target_os = "linux") {
        dirs.push("/var/tmp".into());
    }
    dirs.iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|d| d.flatten())
        .filter(|e| {
            #[cfg(unix)]
            if !std::os::unix::fs::MetadataExt::uid(&match e.metadata() {
                Ok(m) => m,
                Err(_) => return false,
            })
            .eq(&unsafe { libc::getuid() })
            {
                return false;
            }
            named(&e.file_name().to_string_lossy(), names)
        })
        .map(|e| e.path())
        .collect()
}

/// "draw", "draw-1f3a", "Draw.exe.123.dmp" for "draw", but not "drawing" or "draw thing".
fn named(file: &str, names: &[String]) -> bool {
    let file = file.trim_start_matches('.');
    file.match_indices(['-', '_', '.'])
        .map(|(at, _)| at)
        .chain([file.len()])
        .map(|end| plain(&file[..end]))
        .any(|start| start.len() > 3 && names.contains(&start))
}

/// Letters and digits only, so that "Visual Studio Code" equals "visual-studio-code".
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(unix)]
/// Folders in the home folder that Unix-style programs use, for any of these names.
fn dot_folders(home: &Path, names: &[&str]) -> Vec<PathBuf> {
    let want: Vec<String> = names
        .iter()
        .map(|n| plain(n))
        .filter(|n| n.len() > 2)
        .collect();
    let mut out = Vec::new();
    for (dir, dot) in [
        ("", true),
        (".config", false),
        (".cache", false),
        (".local/share", false),
        (".local/state", false),
    ] {
        for e in std::fs::read_dir(home.join(dir))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if dot == name.starts_with('.')
                && want.contains(&plain(&name))
                && !STANDARD.contains(&name.as_str())
            {
                out.push(e.path());
            }
        }
    }
    out
}

#[cfg(unix)]
/// Folders that belong to the system or to many programs, whatever an app is called.
const STANDARD: &[&str] = &[
    ".config", ".cache", ".local", ".ssh", ".gnupg", ".Trash", "Trash",
];

/// Untouched for half a year and named like nothing that is installed.
#[cfg(not(target_os = "macos"))]
fn forgotten(dir: &Path, known: &std::collections::HashSet<String>, skip: &[&str]) -> Vec<PathBuf> {
    let old = crate::now() - 180 * 86400;
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = plain(&e.file_name().to_string_lossy());
            // Any overlap counts as known: a wrong "installed" costs nothing, the opposite does.
            name.len() > 2
                && !skip.iter().any(|s| plain(s) == name)
                && !known
                    .iter()
                    .any(|k| k.len() > 2 && (k.contains(&name) || name.contains(k.as_str())))
        })
        .map(|e| e.path())
        .filter(|p| crate::clean::measure(p).is_ok_and(|m| !m.partial && m.newest < old))
        .collect()
}

/// What the system says an uninstall would remove. Changes nothing.
pub fn preview(r: &Remover) -> String {
    let Some((program, args)) = r.preview.split_first() else {
        return String::new();
    };
    // A refusal to go on is how some package managers end a preview, so the exit code says nothing.
    let out = crate::system::quiet(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    preview_text(&out)
}

/// APT lists what goes as "Purg name [version]"; others print a table that is shown as it is.
fn preview_text(out: &str) -> String {
    let apt: Vec<&str> = out
        .lines()
        .filter_map(|l| l.strip_prefix("Purg ").or(l.strip_prefix("Remv ")))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    if apt.is_empty() {
        out.trim().to_owned()
    } else {
        format!("Packages that go: {}", apt.join(", "))
    }
}

/// Runs a remover's command and returns what it said.
pub fn run_remover(command: &[String]) -> Result<String, String> {
    let (program, args) = command.split_first().ok_or("Nothing to run")?;
    #[cfg(windows)]
    return match crate::win::run(program, &args.join(" "))? {
        0 | 3010 => Ok(String::new()), // 3010: done after a restart
        1602 => Err("Cancelled".into()),
        code => Err(format!("The uninstaller ended with code {code}")),
    };
    #[cfg(unix)]
    {
        let out = crate::system::quiet(program)
            .args(args)
            .output()
            .map_err(|e| format!("{program}: {e}"))?;
        let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_owned();
        if out.status.success() {
            Ok(text(&out.stdout))
        } else if program.ends_with("pkexec") && out.status.code() == Some(126) {
            Err("Cancelled. Nothing was removed.".into()) // the password window was closed
        } else {
            Err(format!("{}\n{}", text(&out.stderr), text(&out.stdout))
                .trim()
                .to_owned())
        }
    }
}

#[cfg(test)]
#[test]
fn temporary_names() {
    let n = ["draw".to_owned()];
    for f in ["draw", "Draw-1f3a", ".draw_lock", "Draw.exe.12.dmp"] {
        assert!(named(f, &n), "{f}");
    }
    assert!(named("gnome-mines-t1", &["gnomemines".to_owned()]));
    for f in ["drawing", "draw thing", "org.draw", "withdraw-1", ""] {
        assert!(!named(f, &n), "{f}");
    }
    assert!(
        !named("vi-1", &["vi".to_owned()]),
        "short names match too much"
    );
}

#[cfg(test)]
#[test]
fn preview_lists_packages() {
    let apt = "Reading...\nPurg draw [1.0]\nPurg draw-data* [1.0]\nInst x";
    assert_eq!(preview_text(apt), "Packages that go: draw, draw-data*");
    assert_eq!(preview_text(" table\n"), "table");
}

#[cfg(test)]
#[test]
fn startup_items_carry_the_name_of_their_app() {
    let item = |program: &str| Startup {
        label: "com.example.agent".into(),
        program: program.into(),
        path: PathBuf::new(),
        enabled: true,
        system: false,
    };
    let inner = "/Applications/Big One.app/Contents/Helpers/Small.app/Contents/MacOS/x";
    assert_eq!(item(inner).name(), "Big One");
    // A plain tool says nothing about whose it is.
    assert_eq!(item("/usr/bin/rsync").name(), "com.example.agent");
}
