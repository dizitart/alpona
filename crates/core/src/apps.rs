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
pub use os::*;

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

fn guess(path: PathBuf, why: &str) -> Pick {
    Pick {
        path,
        reason: why.into(),
        level: Level::Careful,
        keep: None,
    }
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
        } else {
            Err(format!("{}\n{}", text(&out.stderr), text(&out.stdout))
                .trim()
                .to_owned())
        }
    }
}

#[cfg(test)]
#[test]
fn preview_lists_packages() {
    let apt = "Reading...\nPurg draw [1.0]\nPurg draw-data* [1.0]\nInst x";
    assert_eq!(preview_text(apt), "Packages that go: draw, draw-data*");
    assert_eq!(preview_text(" table\n"), "table");
}
