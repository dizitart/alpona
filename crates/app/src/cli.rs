//! Command line: the same engine without a window. A real cleanup needs a saved, reviewed plan.
use alpona_core::{apps, clean::*, human, rules, scan::Scan, system, update};
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
    time::Instant,
};

const HELP: &str = "Alpona: see where disk space went and clean it safely.

  alpona                              open the app
  alpona scan <folder> [--json]       measure a folder
  alpona space                        list purgeable and hidden space (Mac)
  alpona leftovers                    list files of apps that are gone
  alpona junk                         list what the cleanup rules find
  alpona clean <path>... [--permanent] [--save plan.json]
                                      dry run: show what would happen, change nothing
  alpona clean --execute plan.json    carry out a saved plan
  alpona update [--install]           look for a new version, and install it";

type R = Result<(), String>;

pub fn log_file() -> PathBuf {
    data_dir().join("history.jsonl")
}

pub fn data_dir() -> PathBuf {
    let home = alpona_core::home();
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Alpona")
    } else if cfg!(windows) {
        home.join("AppData/Local/Alpona")
    } else {
        home.join(".local/share/alpona")
    }
}

/// `None` means: no command, open the window.
pub fn run(args: &[String]) -> Option<R> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    Some(match a.as_slice() {
        // macOS passes -psn_... or -NS... when it opens an app.
        [] => return None,
        [x, ..] if x.starts_with("-psn") || x.starts_with("-NS") => return None,
        ["scan", rest @ ..] => scan(rest),
        #[cfg(target_os = "macos")]
        ["space"] => space(),
        ["junk"] => junk(),
        ["clean", "--execute", file] => execute_file(file),
        ["clean", rest @ ..] => clean(rest),
        #[cfg(unix)]
        ["__admin", verb, file, hash] => admin(verb, file, hash).map(|t| println!("{t}")),
        #[cfg(windows)]
        ["__admin", verb, file, hash, pipe] => {
            alpona_core::win::answer(pipe, &admin(verb, file, hash))
        }
        ["leftovers"] => leftovers(),
        ["update"] => update(false),
        ["update", "--install"] => update(true),
        ["--version"] => {
            println!("alpona {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["-h" | "--help" | "help"] => {
            println!("{HELP}");
            Ok(())
        }
        _ => Err(HELP.into()),
    })
}

fn update(install: bool) -> R {
    let kind = update::kind();
    if kind == update::Kind::Store {
        println!("The Microsoft Store updates this copy.");
        return Ok(());
    }
    let Some(new) = update::check(&kind)? else {
        println!(
            "Alpona {} is the newest version.",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    };
    println!("Alpona {} is available.", new.version);
    if new.file.is_none() {
        println!(
            "This copy cannot replace itself. Get it at {}",
            update::PAGE
        );
    } else if install {
        let file = update::download(&new, &update::folder(&data_dir()))?;
        update::install(&kind, &file, &new.version)?;
        println!(
            "{}",
            if cfg!(windows) {
                "The installer is running."
            } else {
                "Installed."
            }
        );
    } else {
        println!("To install it: alpona update --install");
    }
    Ok(())
}

fn scan(args: &[&str]) -> R {
    let json = args.contains(&"--json");
    let path = args.iter().find(|a| !a.starts_with("--")).ok_or(HELP)?;
    let start = Instant::now();
    let s = Scan::new(Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
    s.run();
    let secs = start.elapsed().as_secs_f64();
    let (t, bad) = (s.tree(), s.unreadable.lock().unwrap());
    let mut kids: Vec<u32> = t.children(0).collect();
    kids.sort_by_key(|&c| std::cmp::Reverse(t.nodes[c as usize].size));
    if json {
        let children: Vec<_> = kids.iter().map(|&c| serde_json::json!({"path": t.path(c), "bytes": t.nodes[c as usize].size, "files": t.nodes[c as usize].files})).collect();
        let v = serde_json::json!({"path": t.root, "bytes": t.nodes[0].size, "files": s.files.load(Relaxed), "seconds": secs, "unreadable": *bad, "children": children});
        println!("{v:#}");
    } else {
        for &c in kids.iter().take(20) {
            println!(
                "{:>9}  {}",
                human(t.nodes[c as usize].size),
                t.nodes[c as usize].name.display()
            );
        }
        println!(
            "{:>9}  total: {} files in {secs:.2} s",
            human(t.nodes[0].size),
            s.files.load(Relaxed)
        );
        if !bad.is_empty() {
            println!(
                "{} folders could not be read; use --json to list them",
                bad.len()
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn space() -> R {
    let s = alpona_core::space::look();
    println!(
        "{:>9}  purgeable",
        s.purgeable.map_or("unknown".into(), human)
    );
    println!("{:>9}  Time Machine snapshots", s.snapshots.len());
    for (name, why, size) in s.system {
        println!("{:>9}  {name}: {why}", human(size));
    }
    Ok(())
}

fn leftovers() -> R {
    let home = alpona_core::home();
    for p in apps::orphans(&apps::installed(&home), &home) {
        let size = measure(&p.path).map_or(0, |m| m.size);
        println!("{:>9}  {}  ({})", human(size), p.path.display(), p.reason);
    }
    Ok(())
}

fn junk() -> R {
    let home = alpona_core::home();
    for f in rules::find(rules::builtin(), &home, &system::Running::now()) {
        let busy = f
            .busy
            .as_ref()
            .map_or(String::new(), |b| format!("  ({b} is running)"));
        println!(
            "{:>9}  {:<8} {}{busy}",
            human(f.size()),
            format!("{:?}", f.rule.level).to_lowercase(),
            f.rule.name
        );
        for h in &f.hits {
            println!("{:>21}  {}", human(h.measure.size), h.path.display());
        }
    }
    Ok(())
}

fn clean(args: &[&str]) -> R {
    let mut save = None;
    let mut action = Action::Trash;
    let mut picks = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--permanent" => action = Action::Delete,
            "--save" => save = Some(it.next().ok_or(HELP)?),
            x if x.starts_with("--") => return Err(format!("Unknown option {x}\n\n{HELP}")),
            x => picks.push(Pick::chosen(
                std::path::absolute(x).map_err(|e| e.to_string())?,
            )),
        }
    }
    if picks.is_empty() {
        return Err(HELP.into());
    }
    let plan = Plan::build(picks, action, &alpona_core::home());
    show(
        &execute(
            &plan,
            &Options {
                dry: true,
                admin: true,
                log: None,
            },
            |_| {},
        )
        .map_err(|e| e.to_string())?,
    );
    for (p, why) in &plan.refused {
        println!("{:>9}  refused  {}: {why}", "", p.display());
    }
    println!(
        "Dry run: nothing was changed. Would free at least {}.",
        human(plan.freed())
    );
    if let Some(f) = save {
        std::fs::write(f, serde_json::to_vec_pretty(&plan).unwrap()).map_err(|e| e.to_string())?;
        println!("Saved. To carry it out: alpona clean --execute {f}");
    }
    Ok(())
}

fn show(out: &[Outcome]) {
    for o in out {
        let what = match (o.status, o.action) {
            (Status::WouldDo, Action::Trash) => {
                if cfg!(windows) {
                    "would move to Recycle Bin"
                } else {
                    "would move to Trash"
                }
            }
            (Status::WouldDo, Action::Delete) => "would delete",
            (Status::Done, Action::Trash) => {
                if cfg!(windows) {
                    "moved to Recycle Bin"
                } else {
                    "moved to Trash"
                }
            }
            (Status::Done, Action::Delete) => "deleted",
            (Status::Skipped, _) => "skipped",
            (Status::Failed, _) => "failed",
        };
        let detail = if o.detail.is_empty() {
            String::new()
        } else {
            format!(": {}", o.detail)
        };
        println!(
            "{:>9}  {what}  {}{detail}",
            human(o.freed),
            o.path.display()
        );
    }
}

fn execute_file(file: &str) -> R {
    let plan: Plan = serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let out = run_plan(&plan, &log_file(), |_| {})?;
    show(&out);
    if out.iter().all(|o| o.status == Status::Done) {
        Ok(())
    } else {
        Err("Some items were left in place".into())
    }
}

/// Carries out a reviewed plan: normal items here, root-owned items through the administrator prompt.
pub fn run_plan(
    plan: &Plan,
    log: &Path,
    progress: impl FnMut(usize),
) -> Result<Vec<Outcome>, String> {
    let (admin, user): (Vec<Item>, Vec<Item>) =
        plan.items.iter().cloned().partition(|i| i.needs_admin);
    let part = |items| Plan {
        items,
        refused: vec![],
        ..plan.clone()
    };

    let mut out = execute(
        &part(user),
        &Options {
            dry: false,
            admin: false,
            log: Some(log),
        },
        progress,
    )
    .map_err(|e| e.to_string())?;
    if !admin.is_empty() {
        let plan = part(admin);
        let failed = |i: &Item, why: &str| Outcome {
            path: i.path.clone(),
            action: i.action,
            status: Status::Failed,
            detail: format!("Administrator step did not run: {why}"),
            freed: 0,
            trashed_to: None,
        };
        let started: Vec<Outcome> = plan.items.iter().map(|i| failed(i, "")).collect();
        note(log, "start", &started).map_err(|e| e.to_string())?;
        let ran = system::as_admin("clean", &serde_json::to_vec(&plan).unwrap(), &data_dir())
            .and_then(|text| {
                serde_json::from_str::<Vec<Outcome>>(&text).map_err(|e| e.to_string())
            });
        match ran {
            Ok(v) => {
                let _ = note(log, "done", &v);
                out.extend(v);
            }
            Err(why) => out.extend(plan.items.iter().map(|i| failed(i, &why))),
        }
    }
    Ok(out)
}

/// Runs as root, started only by `system::as_admin`. Accepts typed requests, never commands.
fn admin(verb: &str, file: &str, hash: &str) -> Result<String, String> {
    let data = system::admin_request(Path::new(file), hash).map_err(|e| e.to_string())?;
    let bad = |e: serde_json::Error| e.to_string();
    match verb {
        "clean" => {
            let plan: Plan = serde_json::from_slice(&data).map_err(bad)?;
            // No history here: root must not write into a folder the user controls. The app records it.
            let out = execute(
                &plan,
                &Options {
                    dry: false,
                    admin: true,
                    log: None,
                },
                |_| {},
            )
            .map_err(|e| e.to_string())?;
            serde_json::to_string(&out).map_err(bad)
        }
        "measure" => {
            let paths: Vec<PathBuf> = serde_json::from_slice(&data).map_err(bad)?;
            let got: Vec<(PathBuf, u64, u64)> = paths
                .into_iter()
                .filter_map(|p| measure(&p).ok().map(|m| (p, m.size, m.files)))
                .collect();
            serde_json::to_string(&got).map_err(bad)
        }
        "task" => system::run_task_named(&data),
        _ => Err("Unknown request".into()),
    }
}
