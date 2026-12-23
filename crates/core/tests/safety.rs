//! Safety and accuracy tests. Everything they remove is inside a temp folder they made.
#![cfg(unix)]
use alpona_core::{clean::*, dupes, scan::Scan};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("alpona-{name}-{}", std::process::id()));
        fs::create_dir_all(p.join("home")).unwrap();
        Self(p)
    }
    fn put(&self, p: &str, len: usize) -> PathBuf {
        let p = self.0.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        // Different content per file, and never sparse.
        let seed = blake3_like(p.to_str().unwrap());
        fs::write(
            &p,
            (0..len)
                .map(|i| (i as u64).wrapping_mul(seed) as u8 | 1)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        p
    }
    fn home(&self) -> PathBuf {
        self.0.join("home")
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn blake3_like(s: &str) -> u64 {
    s.bytes()
        .fold(7, |h: u64, b| h.wrapping_mul(1_000_003) ^ b as u64)
        | 1
}
fn snapshot(dir: &Path) -> Vec<(PathBuf, u64, u64, i64)> {
    let mut v = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(d).unwrap().flatten() {
            let m = e.path().symlink_metadata().unwrap();
            v.push((e.path(), m.ino(), m.len(), m.mtime_nsec()));
            if m.is_dir() {
                stack.push(e.path());
            }
        }
    }
    v.sort();
    v
}
const DRY: Options = Options {
    dry: true,
    admin: false,
    log: None,
};
const REAL: Options = Options {
    dry: false,
    admin: false,
    log: None,
};
fn run(p: &Plan, o: &Options) -> Vec<Outcome> {
    execute(p, o, |_| {}).unwrap()
}

#[test]
fn dry_run_changes_nothing_and_real_run_matches_it() {
    let t = Tmp::new("dry");
    let picks = vec![
        Pick::chosen(t.put("a/one", 9000)),
        Pick::chosen(t.0.join("b")),
        Pick::chosen(t.0.join("b/in")),
    ];
    t.put("b/in/deep", 5000);
    t.put("b/two", 5000);
    t.put("keep/me", 5000);
    let before = snapshot(&t.0);
    let plan = Plan::build(picks, Action::Delete, &t.home());
    assert_eq!(
        plan.items.len(),
        2,
        "nested pick must merge into its parent"
    );
    let dry = run(&plan, &DRY);
    assert!(dry.iter().all(|o| o.status == Status::WouldDo));
    assert_eq!(before, snapshot(&t.0), "a dry run changed the disk");
    let real = run(&plan, &REAL);
    assert!(real.iter().all(|o| o.status == Status::Done), "{real:?}");
    assert_eq!(
        dry.iter().map(|o| (&o.path, o.freed)).collect::<Vec<_>>(),
        real.iter().map(|o| (&o.path, o.freed)).collect::<Vec<_>>()
    );
    assert!(!t.0.join("b").exists() && !t.0.join("a/one").exists());
    assert!(t.0.join("keep/me").exists() && t.0.join("a").exists());
}

#[test]
fn anything_changed_after_review_is_skipped() {
    let t = Tmp::new("changed");
    let (link, file, dir, parent) = (
        t.put("link", 5000),
        t.put("file", 5000),
        t.0.join("dir"),
        t.put("p/x", 5000),
    );
    t.put("dir/old", 5000);
    let precious = t.put("precious/x", 5000);
    let picks = [&link, &file, &dir, &parent]
        .map(|p| Pick::chosen(p.clone()))
        .to_vec();
    let plan = Plan::build(picks, Action::Delete, &t.home());
    assert_eq!(plan.items.len(), 4);
    // Linux gives a new file the old number at once and stamps changes in steps of up to 10 ms. A file made,
    // reviewed and replaced within one step looks the same; no review by a person is that quick.
    std::thread::sleep(std::time::Duration::from_millis(30));
    fs::remove_file(&link).unwrap();
    symlink(&precious, &link).unwrap(); // file swapped for a link
    fs::remove_file(&file).unwrap();
    t.put("file", 5000); // same name, new file
    t.put("dir/new", 5000); // something new inside a reviewed folder
    fs::rename(t.0.join("p"), t.0.join("p2")).unwrap();
    symlink(t.0.join("precious"), t.0.join("p")).unwrap(); // parent swapped for a link
    let out = run(&plan, &REAL);
    assert!(out.iter().all(|o| o.status == Status::Skipped), "{out:?}");
    assert!(precious.exists() && t.0.join("dir/new").exists() && t.0.join("dir/old").exists());
}

#[test]
fn links_are_removed_not_followed() {
    let t = Tmp::new("links");
    let precious = t.put("precious/x", 5000);
    fs::create_dir(t.0.join("d")).unwrap();
    symlink(t.0.join("precious"), t.0.join("d/to-dir")).unwrap();
    symlink(t.0.join("precious"), t.0.join("top")).unwrap();
    let plan = Plan::build(
        vec![Pick::chosen(t.0.join("d")), Pick::chosen(t.0.join("top"))],
        Action::Delete,
        &t.home(),
    );
    assert!(run(&plan, &REAL).iter().all(|o| o.status == Status::Done));
    assert!(precious.exists() && !t.0.join("d").exists());
}

#[test]
fn protected_paths_are_refused_however_they_are_written() {
    let home = Path::new("/Users/someone");
    for p in [
        "/",
        "/System",
        "/system/Library/x",
        "/SYSTEM/Library",
        "/System/Volumes/Data",
        "/System/Volumes/Data/Users/someone",
        "/System/Volumes/Data/Users/someone/.ssh/id",
        "/usr",
        "/usr/bin/ls",
        "/usr/local",
        "/bin/sh",
        "/private/etc/hosts",
        "/private/var/db/x",
        "/Applications",
        "/Library",
        "/Library/Caches",
        "/Library/Keychains/x",
        "/Users",
        "/Users/someone",
        "/Users/other",
        "/Volumes",
        "/Volumes/Disk",
        "/Volumes/Disk/System/x",
        "/Volumes/Disk/Users",
        "/Users/someone/Documents",
        "/Users/someone/desktop",
        "/Users/someone/Library",
        "/Users/someone/Library/Caches",
        "/Users/someone/Library/Application Support",
        "/Users/someone/.ssh",
        "/Users/someone/.SSH/id_ed25519",
        "/Users/someone/.gnupg/x",
        "/Users/someone/Library/Keychains/login",
        "/Users/someone/Library/Application Support/1Password/x",
        "/Users/someone/.Trash",
        "/Users/someone/.config",
        "/opt/homebrew",
        "/Users/someone/Pictures/Photos Library.photoslibrary/originals/1",
        "/Users/someone/a/../Documents",
        "relative/x",
    ] {
        assert!(
            protected(Path::new(p), home).is_some(),
            "not protected: {p}"
        );
    }
    for p in [
        "/Users/someone/Documents/old.zip",
        "/Users/someone/Library/Caches/com.x",
        "/Users/someone/.Trash/x",
        "/Applications/Foo.app",
        "/Library/Caches/com.x",
        "/private/tmp/x",
        "/usr/local/Cellar/x",
        "/Volumes/Disk/movies",
        "/Users/someone/.sshx",
        "/Systemx/a",
        "/Volumes/Disk/Users/me/x",
        "/System/Volumes/Data/Users/someone/Documents/a",
    ] {
        assert!(
            protected(Path::new(p), home).is_none(),
            "wrongly protected: {p}: {:?}",
            protected(Path::new(p), home)
        );
    }
    let home = r"C:\Users\me";
    for p in [
        r"C:\",
        r"d:\",
        r"C:\Windows",
        r"C:\WINDOWS\System32\x.dll",
        r"C:\Windows\Temp",
        r"C:\Windows\SoftwareDistribution",
        r"C:\Windows.old",
        r"D:\Windows\x",
        r"C:\Program Files",
        r"C:\Program Files\WindowsApps\x",
        r"C:\ProgramData\Microsoft\Crypto\x",
        r"C:\$Recycle.Bin",
        r"C:\$Recycle.Bin\S-1-5-21-1",
        r"C:\Users",
        r"C:\Users\other",
        r"C:\Users\me",
        r"C:\Users\me\Documents",
        r"C:\Users\me\OneDrive - Work",
        r"C:\Users\me\NTUSER.DAT",
        r"C:\Users\me\ntuser.dat.LOG1",
        r"C:\Users\me\.ssh\id",
        r"C:\Users\me\AppData\Local",
        r"C:\Users\me\AppData\Roaming\Microsoft",
        r"C:\Users\me\AppData\Roaming\Microsoft\Protect\x",
        r"C:\pagefile.sys",
        r"C:\Windows.\System32",
        r"C:\Users\me\a\..\Documents",
        r"C:\x:stream",
        r"\\server\share\x",
        r"\\?\Volume{1}\x",
        r"relative\x",
        r"C:x",
    ] {
        assert!(protected_windows(p, home).is_some(), "not protected: {p}");
    }
    for p in [
        r"C:\Windows\Temp\x",
        r"C:\Windows\SoftwareDistribution\Download\x",
        r"C:\$Recycle.Bin\S-1-5-21-1\$Rabc",
        r"C:\Program Files\Draw",
        r"C:\ProgramData\Draw",
        r"C:\Users\me\Documents\old.zip",
        r"C:\Users\me\AppData\Local\Temp\x",
        r"C:\Users\me\AppData\Local\Draw",
        r"C:\Users\me\AppData\Local\Microsoft\Windows\Explorer\thumbcache_96.db",
        r"D:\Games\x",
        r"C:\Windowsx",
    ] {
        assert_eq!(protected_windows(p, home), None, "wrongly protected: {p}");
    }
    // Through a link: the parent is resolved before the check.
    let t = Tmp::new("prot");
    symlink("/usr", t.0.join("innocent")).unwrap();
    let plan = Plan::build(
        vec![
            Pick::chosen(t.0.join("innocent/bin")),
            Pick::chosen("/etc/hosts"),
        ],
        Action::Delete,
        &t.home(),
    );
    assert!(plan.items.is_empty() && plan.refused.len() == 2, "{plan:?}");
}

#[test]
fn a_forged_plan_cannot_pass_protection() {
    let t = Tmp::new("forged");
    let home = t.home();
    t.put("home/Documents/x", 5000);
    let plan = Plan::build(
        vec![Pick::chosen(home.join("Documents/x"))],
        Action::Delete,
        &home,
    );
    let json = serde_json::to_string(&plan)
        .unwrap()
        .replace("Documents/x", "Documents");
    let forged: Plan = serde_json::from_str(&json).unwrap();
    assert_eq!(run(&forged, &REAL)[0].status, Status::Skipped);
    assert!(home.join("Documents/x").exists());
}

#[test]
fn history_records_start_and_finish_and_trash_restores() {
    let t = Tmp::new("log");
    let f = t.put("alpona-restore-test", 5000);
    let log = t.0.join("history.jsonl");
    let plan = Plan::build(vec![Pick::chosen(&f)], Action::Trash, &t.home());
    let out = run(
        &plan,
        &Options {
            log: Some(&log),
            ..REAL
        },
    );
    assert_eq!(out[0].status, Status::Done, "{out:?}");
    assert!(!f.exists());
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.lines().count() == 2 && text.contains("\"start\"") && text.contains("\"done\""));
    let h = history(&log);
    restore(&h[0].outcome).unwrap();
    assert_eq!(fs::metadata(&f).unwrap().len(), 5000);
    // Restoring never overwrites.
    let plan = Plan::build(vec![Pick::chosen(&f)], Action::Trash, &t.home());
    let out = run(&plan, &REAL);
    fs::write(&f, "new").unwrap();
    assert!(restore(&out[0]).is_err());
    fs::remove_file(&f).unwrap();
    restore(&out[0]).unwrap();
}

#[test]
fn nothing_is_removed_when_history_cannot_be_written() {
    let t = Tmp::new("nolog");
    let f = t.put("x", 5000);
    let plan = Plan::build(vec![Pick::chosen(&f)], Action::Delete, &t.home());
    assert!(
        execute(
            &plan,
            &Options {
                log: Some(&t.home()),
                ..REAL
            },
            |_| {}
        )
        .is_err()
    );
    assert!(f.exists());
}

#[test]
fn duplicates_are_exact_and_one_copy_always_stays() {
    let t = Tmp::new("dupes");
    let a = t.put("a", 300_000);
    let (b, c, near, hard, link) = (
        t.0.join("b"),
        t.0.join("c"),
        t.0.join("near"),
        t.0.join("hard"),
        t.0.join("link"),
    );
    fs::copy(&a, &b).unwrap();
    fs::write(&c, fs::read(&a).unwrap()).unwrap();
    let mut data = fs::read(&a).unwrap();
    data[150_000] ^= 2; // same size and ends, different middle
    fs::write(&near, data).unwrap();
    fs::hard_link(&a, &hard).unwrap();
    symlink(&a, &link).unwrap();
    let all = vec![
        a.clone(),
        b.clone(),
        c.clone(),
        near.clone(),
        hard,
        link.clone(),
    ];
    let g = dupes::find(all, &false.into(), &0.into());
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].files.len(), 3);
    let pick = |p: &PathBuf, keep: &PathBuf| Pick {
        keep: Some(keep.clone()),
        ..Pick::chosen(p)
    };
    // Choosing every copy is refused.
    let plan = Plan::build(
        vec![pick(&a, &b), pick(&b, &a), pick(&c, &a)],
        Action::Delete,
        &t.home(),
    );
    assert!(plan.items.is_empty(), "{plan:?}");
    // The kept copy changes after review: the duplicate stays.
    let plan = Plan::build(vec![pick(&b, &c)], Action::Delete, &t.home());
    fs::copy(&near, &c).unwrap();
    assert_eq!(run(&plan, &REAL)[0].status, Status::Skipped);
    // A link to the file is not a copy of it.
    assert!(!dupes::same_content(&a, &link).unwrap());
}

#[test]
fn scan_totals_are_exact() {
    let t = Tmp::new("scan");
    let root = t.0.join("root");
    t.put("root/big", 3_000_000);
    for i in 0..500 {
        t.put(&format!("root/d{}/f{i}", i % 7), 100 + i * 37);
    }
    t.put("root/ünï/日本", 5000);
    fs::hard_link(root.join("big"), root.join("big-link")).unwrap();
    symlink(&root, root.join("loop")).unwrap();
    fs::File::create(root.join("sparse"))
        .unwrap()
        .set_len(1 << 30)
        .unwrap();
    t.put("root/locked/x", 5000);
    fs::set_permissions(root.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
    // Folders themselves take space on Linux file systems; the map shows only what is in them.
    let sum = if cfg!(target_os = "macos") {
        r#"du -sk "$0""#
    } else {
        r#"find "$0" ! -type d -printf '%i %k\n' 2>/dev/null | sort -u | awk '{s+=$2} END {print s}'"#
    };
    let du = Command::new("/bin/sh")
        .args(["-c", sum])
        .arg(&root)
        .output()
        .unwrap()
        .stdout;
    let du: u64 = String::from_utf8(du)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let s = Scan::new(&root).unwrap();
    s.run();
    fs::set_permissions(root.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
    let mut tree = s.tree();
    assert_eq!(tree.nodes[0].size.div_ceil(1024), du);
    assert_eq!(s.unreadable.lock().unwrap().len(), 1);
    // Parents equal the sum of their parts, and removal keeps that true.
    let check = |tree: &alpona_core::scan::Tree| {
        for (i, n) in tree
            .nodes
            .iter()
            .enumerate()
            .filter(|n| n.1.kind == alpona_core::list::Kind::Dir)
        {
            let kids: u64 = tree
                .children(i as u32)
                .map(|c| tree.nodes[c as usize].size)
                .sum();
            assert_eq!(n.size, kids + n.small);
        }
    };
    check(&tree);
    let before = tree.nodes[0].size;
    let gone = tree.nodes[tree.find(&root.join("d3")).unwrap() as usize].size;
    tree.remove(&root.join("d3"));
    check(&tree);
    assert_eq!(tree.nodes[0].size, before - gone);
}

#[test]
#[cfg(target_os = "macos")]
fn clones_promise_only_what_they_free() {
    let t = Tmp::new("clone");
    let a = t.put("a", 4_000_000);
    if !Command::new("/bin/cp")
        .args(["-c"])
        .args([&a, &t.0.join("b")])
        .status()
        .unwrap()
        .success()
    {
        return; // this disk has no clones
    }
    let m = measure(&t.0.join("b")).unwrap();
    assert!(m.size >= 4_000_000 && m.freed < 100_000, "{m:?}");
}

#[test]
fn a_request_changed_after_approval_is_refused() {
    use alpona_core::system::admin_request;
    let t = Tmp::new("admin");
    t.put("request", 100);
    let file = t.0.join("request");
    let hash = blake3::hash(&fs::read(&file).unwrap()).to_hex().to_string();
    assert!(admin_request(&file, &hash).is_ok());
    t.put("request", 101);
    assert!(admin_request(&file, &hash).is_err());
}
