//! Finds junk. Rules are data in `rules/*.toml`, compiled in; none are ever downloaded.
use crate::{
    clean::{Level, Measure, Pick, measure, protected},
    scan::Scan,
    system::Running,
};
use rayon::prelude::*;
use serde::Deserialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize)]
pub struct Rule {
    pub id: String,
    pub group: String,
    pub name: String,
    pub why: String,
    pub level: Level,
    pub paths: Vec<String>,
    #[serde(default)]
    pub skip: Vec<String>,
    #[serde(default)]
    pub days: i64,
    #[serde(default)]
    pub app: String,
}

pub struct Hit {
    pub path: PathBuf,
    pub measure: Measure,
}

pub struct Found {
    pub rule: Rule,
    pub hits: Vec<Hit>,
    /// Set when the owning app is running; nothing here may be selected.
    pub busy: Option<String>,
}

impl Found {
    pub fn size(&self) -> u64 {
        self.hits.iter().map(|h| h.measure.size).sum()
    }
    pub fn picks(&self) -> Vec<Pick> {
        let of = |h: &Hit| Pick {
            path: h.path.clone(),
            reason: self.rule.name.clone(),
            level: self.rule.level,
            keep: None,
        };
        if self.busy.is_some() {
            vec![]
        } else {
            self.hits.iter().map(of).collect()
        }
    }
}

pub fn builtin() -> Vec<Rule> {
    #[derive(Deserialize)]
    struct File {
        rule: Vec<Rule>,
    }
    // ponytail: Windows and Linux rule files come with M9 and M10.
    toml::from_str::<File>(include_str!("../../../rules/macos.toml"))
        .expect("built-in rules are valid")
        .rule
}

/// Matches one name against a pattern where `*` is any run of characters.
fn wild(pat: &str, name: &str) -> bool {
    match pat.split_once('*') {
        None => pat == name,
        Some((head, rest)) => name.strip_prefix(head).is_some_and(|tail| {
            (0..=tail.len())
                .filter(|&i| tail.is_char_boundary(i))
                .any(|i| wild(rest, &tail[i..]))
        }),
    }
}

fn expand(pattern: &str, home: &Path) -> Vec<PathBuf> {
    #[cfg(unix)]
    let pattern = pattern.replace("{uid}", &unsafe { libc::getuid() }.to_string());
    let (mut at, rest) = match pattern.strip_prefix("~/") {
        Some(r) => (vec![home.to_owned()], r.to_owned()),
        None => (
            vec![PathBuf::from("/")],
            pattern.trim_start_matches('/').to_owned(),
        ),
    };
    for part in rest.split('/') {
        at = at
            .into_iter()
            .flat_map(|dir| -> Vec<PathBuf> {
                if !part.contains('*') {
                    let p = dir.join(part);
                    return if p.symlink_metadata().is_ok() {
                        vec![p]
                    } else {
                        vec![]
                    };
                }
                let Ok(rd) = std::fs::read_dir(&dir) else {
                    return vec![];
                };
                rd.flatten()
                    .filter(|e| wild(part, &e.file_name().to_string_lossy()))
                    .map(|e| e.path())
                    .collect()
            })
            .collect();
    }
    at
}

pub fn find(rules: Vec<Rule>, home: &Path, running: &Running) -> Vec<Found> {
    let mut taken: HashSet<PathBuf> = HashSet::new();
    let now = crate::now();
    let mut jobs: Vec<(Rule, Vec<PathBuf>, Option<String>)> = Vec::new();
    for rule in rules {
        let mut paths = Vec::new();
        for p in rule.paths.iter().flat_map(|p| expand(p, home)) {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let skipped = rule.skip.iter().any(|s| {
                p.components()
                    .any(|c| wild(s, &c.as_os_str().to_string_lossy()))
            });
            // `.DS_Store` and lock files only hold Finder and tool state.
            if skipped || name == ".DS_Store" || protected(&p, home).is_some() {
                continue;
            }
            // Claimed by an earlier, more specific rule, or contains something that is.
            if taken.iter().any(|t| p.starts_with(t) || t.starts_with(&p)) {
                continue;
            }
            // The cache of a running app is in use, whatever rule found it.
            // Only its own name and bundle ids count: a program called "data" must not hide every folder "Data".
            let ids = p
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .filter(|c| c.matches('.').count() >= 2);
            if running.has(&name) || ids.into_iter().any(|c| running.has(&c)) {
                continue;
            }
            paths.push(p);
        }
        taken.extend(paths.iter().cloned());
        let busy = (!rule.app.is_empty() && running.has(&rule.app)).then(|| rule.app.clone());
        jobs.push((rule, paths, busy));
    }
    jobs.into_par_iter()
        .map(|(rule, paths, busy)| {
            let mut hits: Vec<Hit> = paths
                .into_par_iter()
                .filter_map(|path| {
                    Some(Hit {
                        measure: measure(&path).ok()?,
                        path,
                    })
                })
                .filter(|h| {
                    h.measure.size > 0
                        && (rule.days == 0 || h.measure.newest < now - rule.days * 86400)
                })
                .collect();
            hits.sort_by_key(|h| std::cmp::Reverse(h.measure.size));
            Found { rule, hits, busy }
        })
        .filter(|f| !f.hits.is_empty())
        .collect()
}

/// Build folders of projects nobody touched for a month, found in a finished scan.
pub fn projects(scan: &Scan, home: &Path) -> Option<Found> {
    // (folder, file next to it that proves what it is)
    const BUILD: &[(&str, &str)] = &[
        ("node_modules", "package.json"),
        ("target", "Cargo.toml"),
        ("Pods", "Podfile"),
        (".gradle", "settings.gradle"),
    ];
    let mut found = Vec::new();
    let tree = scan.tree();
    let mut stack = vec![0];
    while let Some(id) = stack.pop() {
        for c in tree.children(id) {
            let n = &tree.nodes[c as usize];
            if n.kind != crate::list::Kind::Dir {
                continue;
            }
            match BUILD.iter().find(|b| *n.name == *b.0) {
                Some((_, proof)) if n.size > 10_000_000 => found.push((tree.path(c), *proof)),
                Some(_) => {}
                None if [
                    "Library",
                    ".Trash",
                    ".npm",
                    ".cargo",
                    "System",
                    "Applications",
                ]
                .iter()
                .any(|s| *n.name == **s) => {}
                None => stack.push(c),
            }
        }
    }
    drop(tree); // measuring is slow; the window needs the tree meanwhile
    let old = crate::now() - 30 * 86400;
    let mut hits: Vec<Hit> = found
        .into_par_iter()
        .filter(|(p, proof)| p.with_file_name(proof).is_file() && protected(p, home).is_none())
        .filter_map(|(path, _)| {
            Some(Hit {
                measure: measure(&path).ok()?,
                path,
            })
        })
        .filter(|h| h.measure.newest < old)
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.measure.size));
    let rule = Rule {
        id: "projects".into(),
        group: "Developer files".into(),
        name: "Build folders of idle projects".into(),
        why: "node_modules, target and similar, untouched for a month. An install or build recreates them.".into(),
        level: Level::Review,
        paths: vec![],
        skip: vec![],
        days: 30,
        app: String::new(),
    };
    (!hits.is_empty()).then_some(Found {
        rule,
        hits,
        busy: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards() {
        assert!(
            wild("com.apple.*", "com.apple.Safari")
                && wild("*.dmg", "a.b.dmg")
                && wild("a*c*e", "abcde")
        );
        assert!(
            !wild("com.apple.*", "com.applet")
                && !wild("*.dmg", "x.dmg.txt")
                && !wild("*.pkg", "pkg")
        );
    }

    /// Every rule: matches what it says, and leaves the neighbours alone.
    #[test]
    fn rules_match_only_their_targets() {
        let tmp = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("alpona-rules-{}", std::process::id()));
        let home = tmp.join("home");
        let put = |p: &str| {
            let p = home.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, vec![1; 8192]).unwrap();
        };
        let hit = [
            ("chrome-cache", "Library/Caches/Google/Chrome/x"),
            ("app-cache", "Library/Caches/org.example.app/x"),
            (
                "app-cache",
                "Library/Containers/org.example.app/Data/Library/Caches/x",
            ),
            ("trash", ".Trash/old.txt"),
            ("cargo-cache", ".cargo/registry/src/idx/x"),
            ("ai-models", ".cache/huggingface/x"),
            ("tool-cache", ".cache/thing/x"),
            ("xcode-derived", "Library/Developer/Xcode/DerivedData/App/x"),
            ("xcode-archives", "Library/Developer/Xcode/Archives/2026/x"),
            (
                "ios-backups",
                "Library/Application Support/MobileSync/Backup/id/x",
            ),
            (
                "chrome-privacy",
                "Library/Application Support/Google/Chrome/Default/History",
            ),
            ("safari-privacy", "Library/Safari/History.db"),
        ];
        let miss = [
            "Documents/thesis.txt",
            "Downloads/new.dmg",
            "Library/Caches/com.apple.bird/x",
            "Library/Containers/com.apple.Notes/Data/Library/Caches/x",
            "Library/Containers/org.example.app/Data/Documents/x",
            "Library/Preferences/org.example.app.plist",
            "Library/Application Support/Google/Chrome/Default/Bookmarks",
            "Library/Application Support/Google/Chrome/Default/Login Data",
            "Library/Safari/Bookmarks.plist",
            "Library/Logs/today.log",
            ".cargo/bin/tool",
            ".cargo/credentials.toml",
            ".ssh/id",
        ];
        hit.iter().for_each(|h| put(h.1));
        miss.iter().for_each(|m| put(m));
        let rules = builtin().into_iter().map(|mut r| {
            r.paths.retain(|p| p.starts_with("~/")); // stay inside the fixture
            r
        });
        let found = find(rules.collect(), &home, &Running::default());
        for (id, p) in hit {
            let f = found
                .iter()
                .find(|f| f.rule.id == id)
                .unwrap_or_else(|| panic!("{id} found nothing"));
            assert!(
                f.hits.iter().any(|h| home.join(p).starts_with(&h.path)),
                "{id} missed {p}"
            );
        }
        for p in miss {
            for f in &found {
                assert!(
                    !f.hits.iter().any(|h| home.join(p).starts_with(&h.path)),
                    "{} wrongly matched {p}",
                    f.rule.id
                );
            }
        }
        // A running browser protects its cache.
        let found = find(
            vec![
                builtin()
                    .into_iter()
                    .find(|r| r.id == "chrome-cache")
                    .unwrap(),
            ],
            &home,
            &Running::of(&["Google Chrome"]),
        );
        assert!(found[0].busy.is_some() && found[0].picks().is_empty());
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
