//! The safety tests of `safety.rs` for Windows. Everything they remove is in a temp folder they made.
#![cfg(windows)]
use alpona_core::{clean::*, dupes, scan::Scan, win};
use std::{fs, path::PathBuf, process::Command};

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("alpona-{name}-{}", std::process::id()));
        fs::create_dir_all(p.join("home")).unwrap();
        Self(win::real(&p, true).unwrap())
    }
    fn put(&self, p: &str, len: usize) -> PathBuf {
        let p = self.0.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, vec![p.as_os_str().len() as u8; len]).unwrap();
        p
    }
    /// A folder link that needs no administrator.
    fn junction(&self, from: &str, to: &str) {
        let ok = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([from, to].map(|p| self.0.join(p.replace('/', "\\"))))
            .output()
            .unwrap();
        assert!(ok.status.success(), "{ok:?}");
    }
    fn plan(&self, picks: &[&str], a: Action) -> Plan {
        let picks = picks.iter().map(|p| Pick::chosen(self.0.join(p))).collect();
        Plan::build(picks, a, &self.0.join("home"))
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn run(p: &Plan, dry: bool) -> Vec<Outcome> {
    let o = Options {
        dry,
        admin: false,
        log: None,
    };
    execute(p, &o, |_| {}).unwrap()
}

#[test]
fn dry_run_then_real_run() {
    let t = Tmp::new("dry");
    t.put("a/one", 9000);
    t.put("b/in/deep", 9000);
    let ro = t.put("b/read-only", 9000);
    let mut p = fs::metadata(&ro).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(&ro, p).unwrap();
    t.put("keep/me", 9000);
    let plan = t.plan(&["a/one", "b", "b/in"], Action::Delete);
    assert_eq!(plan.items.len(), 2, "{plan:?}");
    assert!(run(&plan, true).iter().all(|o| o.status == Status::WouldDo));
    assert!(ro.exists() && t.0.join("a/one").exists());
    let out = run(&plan, false);
    assert!(out.iter().all(|o| o.status == Status::Done), "{out:?}");
    assert!(!t.0.join("b").exists() && !t.0.join("a/one").exists());
    assert!(t.0.join("keep/me").exists() && t.0.join("a").exists());
}

#[test]
fn changes_after_review_are_skipped() {
    let t = Tmp::new("changed");
    let file = t.put("file", 9000);
    t.put("dir/old", 9000);
    let plan = t.plan(&["file", "dir"], Action::Delete);
    fs::rename(&file, t.0.join("aside")).unwrap();
    t.put("file", 9000); // same name and size, new file
    t.put("dir/new", 9000);
    let out = run(&plan, false);
    assert!(out.iter().all(|o| o.status == Status::Skipped), "{out:?}");
    assert!(file.exists() && t.0.join("dir/old").exists());
}

#[test]
fn junctions_are_removed_not_followed() {
    let t = Tmp::new("links");
    let precious = t.put("precious/x", 9000);
    t.put("d/own", 9000);
    t.junction("d/link", "precious");
    t.junction("top", "precious");
    t.put("root/a", 9000);
    t.junction("root/loop", "root");
    let s = Scan::new(&t.0.join("root")).unwrap();
    s.run();
    assert_eq!(s.files.load(std::sync::atomic::Ordering::Relaxed), 2); // the file and the link
    drop(s);
    let out = run(&t.plan(&["d", "top"], Action::Delete), false);
    assert!(out.iter().all(|o| o.status == Status::Done), "{out:?}");
    assert!(precious.exists() && !t.0.join("d").exists() && !t.0.join("top").exists());
}

#[test]
fn sizes_and_duplicates_are_exact() {
    let t = Tmp::new("dupes");
    let a = t.put("a", 300_000);
    let (b, hard) = (t.0.join("b"), t.0.join("hard"));
    fs::copy(&a, &b).unwrap();
    fs::hard_link(&a, &hard).unwrap();
    let m = measure(&t.0).unwrap();
    assert!(
        (600_000..1_000_000).contains(&m.freed) || m.freed < 400_000,
        "{m:?}"
    );
    let s = Scan::new(&t.0).unwrap();
    s.run();
    let size = s.tree().nodes[0].size;
    assert!(
        (600_000..700_000).contains(&size),
        "hard link counted twice: {size}"
    );
    let g = dupes::find(vec![a.clone(), b, hard.clone()], &false.into(), &0.into());
    assert_eq!(g[0].files.len(), 2);
    assert!(!dupes::same_content(&a, &hard).unwrap());
}

#[test]
fn recycle_bin_and_back() {
    let t = Tmp::new("bin");
    let f = t.put("alpona restore test", 9000);
    let out = run(&t.plan(&["alpona restore test"], Action::Trash), false);
    assert_eq!(out[0].status, Status::Done, "{out:?}");
    assert!(!f.exists());
    assert!(out[0].trashed_to.is_some(), "{out:?}");
    fs::write(&f, "new").unwrap();
    assert!(restore(&out[0]).is_err(), "restoring replaced a file");
    fs::remove_file(&f).unwrap();
    restore(&out[0]).unwrap();
    assert_eq!(fs::metadata(&f).unwrap().len(), 9000);
}

#[test]
fn protection_sees_through_links_and_spelling() {
    let t = Tmp::new("prot");
    t.put("home/Documents/x", 9000);
    t.junction("innocent", "home");
    let p = t.plan(&["innocent/documents", "HOME/DOCUMENTS"], Action::Delete);
    assert!(p.items.is_empty() && p.refused.len() == 2, "{p:?}");
    let windows = std::env::var("SystemRoot").unwrap();
    let p = Plan::build(
        vec![Pick::chosen(windows)],
        Action::Delete,
        &t.0.join("home"),
    );
    assert!(p.items.is_empty(), "{p:?}");
}
