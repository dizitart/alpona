//! The table of known files: which app writes where. Built by `tools/known.py` from public lists.
use super::plain;
use crate::rules::wild;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[cfg(target_os = "macos")]
const TABLE: &str = include_str!("../../../../rules/known/macos.tsv");
#[cfg(windows)]
const TABLE: &str = include_str!("../../../../rules/known/windows.tsv");
#[cfg(not(any(windows, target_os = "macos")))]
const TABLE: &str = include_str!("../../../../rules/known/linux.tsv");

struct Entry<'a> {
    name: &'a str,
    keys: Vec<&'a str>,
    paths: Vec<&'a str>,
}

fn parse(table: &str) -> impl Iterator<Item = Entry<'_>> {
    table.lines().filter_map(|l| {
        let mut f = l.split('\t');
        Some(Entry {
            name: f.next()?,
            keys: f.next()?.split('|').collect(),
            paths: f.collect(),
        })
    })
}

static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| parse(TABLE).collect());

/// Finds what a path with `*` stands for. Folders are listed once.
#[derive(Default)]
struct Finder(HashMap<PathBuf, Vec<String>>);

impl Finder {
    fn find(&mut self, path: &str, home: &Path) -> Vec<PathBuf> {
        let (root, rest) = if let Some(r) = path.strip_prefix("~/") {
            (home.to_owned(), r)
        } else if let Some(r) = path.strip_prefix("{programdata}/") {
            let Some(d) = std::env::var_os("ProgramData") else {
                return vec![];
            };
            (d.into(), r)
        } else {
            (PathBuf::from("/"), path.trim_start_matches('/'))
        };
        let mut at = vec![root];
        for part in rest.split('/') {
            at = at
                .into_iter()
                .flat_map(|dir| {
                    if !part.contains('*') {
                        return vec![dir.join(part)];
                    }
                    let names = self.0.entry(dir.clone()).or_insert_with(|| {
                        let list = std::fs::read_dir(&dir).into_iter().flatten().flatten();
                        list.map(|e| e.file_name().to_string_lossy().into_owned())
                            .collect()
                    });
                    let part = part.to_lowercase();
                    let hits = names.iter().filter(|n| wild(&part, &n.to_lowercase()));
                    hits.map(|n| dir.join(n)).collect()
                })
                .collect();
        }
        at.retain(|p| p.symlink_metadata().is_ok());
        at
    }
}

/// The files on this disk that the table lists for an app with one of these names.
pub fn files(names: &[String], home: &Path) -> Vec<PathBuf> {
    let names: HashSet<&str> = names.iter().map(String::as_str).collect();
    let mut f = Finder::default();
    ENTRIES
        .iter()
        .filter(|e| e.keys.iter().any(|k| names.contains(k)))
        .flat_map(|e| &e.paths)
        .flat_map(|p| f.find(p, home))
        .collect()
}

/// Files of apps that are not among `here`, with the name of the app.
pub fn gone(here: &HashSet<String>, home: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut f = Finder::default();
    let mut out = Vec::new();
    for e in ENTRIES.iter() {
        let hits: Vec<PathBuf> = e.paths.iter().flat_map(|p| f.find(p, home)).collect();
        // "docker" is there when "Docker Desktop" is. A wrong "installed" costs nothing.
        let near = |k: &str| {
            here.contains(k)
                || here.iter().any(|h| {
                    h.len().min(k.len()) > 4 && (h.starts_with(k) || k.starts_with(h.as_str()))
                })
        };
        if !hits.is_empty() && !near(&plain(e.name)) && !e.keys.iter().any(|k| near(k)) {
            out.extend(hits.into_iter().map(|p| (e.name, p)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clean::{protected, protected_windows};

    /// No line may name a whole shared folder, a personal folder or anything protected.
    #[test]
    fn tables_hold_only_app_files() {
        for (system, table, least) in [
            (
                "macos",
                include_str!("../../../../rules/known/macos.tsv"),
                4000,
            ),
            (
                "windows",
                include_str!("../../../../rules/known/windows.tsv"),
                1500,
            ),
            (
                "linux",
                include_str!("../../../../rules/known/linux.tsv"),
                700,
            ),
        ] {
            let all: Vec<Entry> = parse(table).collect();
            assert!(all.len() > least, "{system}: {}", all.len());
            for e in &all {
                assert!(
                    !e.paths.is_empty() && e.keys.iter().all(|k| k.len() > 2 && plain(k) == *k)
                );
                for p in &e.paths {
                    let at = format!("{system}: {}: {p}", e.name);
                    assert!(
                        !p.contains("..") && !p.ends_with('/') && !p.ends_with("/*"),
                        "{at}"
                    );
                    // Any name a wildcard can stand for will do.
                    let real = p.replace('*', "x");
                    let why = if system == "windows" {
                        let p = real
                            .replace('/', "\\")
                            .replace("{programdata}", r"C:\ProgramData");
                        protected_windows(&p.replacen('~', r"C:\Users\me", 1), r"C:\Users\me")
                    } else if cfg!(windows) {
                        None // Windows cannot judge the paths of other systems.
                    } else {
                        protected(
                            Path::new(&real.replacen('~', "/Users/me", 1)),
                            Path::new("/Users/me"),
                        )
                    };
                    assert_eq!(why, None, "{at}");
                    let low = p.to_lowercase();
                    for system in [
                        "globalpreferences",
                        "/clouddocs/",
                        "/safari",
                        "/packages/microsoft",
                        "{programdata}/microsoft",
                        "/local/microsoft/",
                        "/roaming/microsoft/",
                        "/.ssh",
                        "/.gnupg",
                        "keychain",
                    ] {
                        assert!(!low.contains(system), "{at}");
                    }
                    let first = p.trim_start_matches("~/").split('/').next().unwrap();
                    assert!(
                        ["Library", "AppData", "{programdata}", "", "Users"].contains(&first)
                            || first.starts_with('.') && first.len() > 2,
                        "{at}"
                    );
                }
            }
        }
    }

    #[test]
    fn finds_files_of_known_and_gone_apps() {
        let home = std::env::temp_dir().join(format!("alpona-known-{}", std::process::id()));
        let (mine, other) = if cfg!(target_os = "macos") {
            (
                "Library/Application Support/Slack",
                "Library/Application Support/discord",
            )
        } else if cfg!(windows) {
            ("AppData/Roaming/Slack", "AppData/Roaming/discord")
        } else {
            (".config/Slack", ".config/discord")
        };
        for d in [mine, other] {
            std::fs::create_dir_all(home.join(d)).unwrap();
        }
        assert_eq!(files(&["slack".into()], &home), [home.join(mine)]);
        assert!(files(&["slac".into()], &home).is_empty());
        let here = HashSet::from(["slackdesktop".to_owned()]);
        let gone: Vec<PathBuf> = gone(&here, &home)
            .into_iter()
            .filter(|g| g.1.starts_with(&home))
            .map(|g| g.1)
            .collect();
        assert!(
            gone.iter()
                .all(|p| p.ends_with(other.rsplit('/').next().unwrap()) || p.ends_with("Discord")),
            "{gone:?}"
        );
        assert!(!gone.is_empty());
        std::fs::remove_dir_all(&home).unwrap();
    }
}
