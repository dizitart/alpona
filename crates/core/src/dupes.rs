//! Finds files with identical content: same size, then same ends, then same full hash.
use rayon::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
};

pub struct Group {
    pub size: u64,
    /// Oldest first; the first is suggested as the one to keep.
    pub files: Vec<PathBuf>,
}

const BLOCK: usize = 64 * 1024;

/// `files` must not contain cloud placeholders; [`candidates`] leaves them out.
pub fn find(files: Vec<PathBuf>, cancel: &AtomicBool, read: &AtomicU64) -> Vec<Group> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut seen = HashSet::new();
    for f in files {
        let Ok(m) = f.symlink_metadata() else {
            continue;
        };
        #[cfg(unix)]
        if !seen.insert((
            std::os::unix::fs::MetadataExt::dev(&m),
            std::os::unix::fs::MetadataExt::ino(&m),
        )) {
            continue; // a hard link is the same file, not a duplicate
        }
        #[cfg(not(unix))]
        if !seen.insert(f.clone()) {
            continue;
        }
        if m.is_file() && m.len() > 0 {
            by_size.entry(m.len()).or_default().push(f);
        }
    }
    let mut groups: Vec<Group> = by_size
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .collect::<Vec<_>>()
        .into_par_iter()
        .flat_map(|(size, v)| {
            let ends = split(v, |p| hash_ends(p, size, read), cancel);
            let full = ends
                .into_iter()
                .flat_map(|v| split(v, |p| hash_all(p, cancel, read), cancel));
            full.map(|files| Group { size, files }).collect::<Vec<_>>()
        })
        .collect();
    for g in &mut groups {
        g.files
            .sort_by_key(|p| (p.metadata().and_then(|m| m.modified()).ok(), p.clone()));
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.size * (g.files.len() as u64 - 1)));
    groups
}

fn split(
    v: Vec<PathBuf>,
    key: impl Fn(&Path) -> io::Result<blake3::Hash> + Sync,
    cancel: &AtomicBool,
) -> Vec<Vec<PathBuf>> {
    let mut m: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
    let hashed: Vec<_> = v
        .into_par_iter()
        .filter(|_| !cancel.load(Relaxed))
        .filter_map(|p| Some((*key(&p).ok()?.as_bytes(), p)))
        .collect();
    for (h, p) in hashed {
        m.entry(h).or_default().push(p);
    }
    m.into_values().filter(|v| v.len() > 1).collect()
}

fn hash_ends(p: &Path, size: u64, read: &AtomicU64) -> io::Result<blake3::Hash> {
    let mut f = File::open(p)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0; BLOCK];
    for at in [0, size.saturating_sub(BLOCK as u64)] {
        f.seek(SeekFrom::Start(at))?;
        let want = buf.len().min(size as usize);
        f.read_exact(&mut buf[..want])?;
        h.update(&buf[..want]);
        read.fetch_add(want as u64, Relaxed);
    }
    Ok(h.finalize())
}

fn hash_all(p: &Path, cancel: &AtomicBool, read: &AtomicU64) -> io::Result<blake3::Hash> {
    let mut f = File::open(p)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        if cancel.load(Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(h.finalize());
        }
        h.update(&buf[..n]);
        read.fetch_add(n as u64, Relaxed);
    }
}

/// Two different files with the same bytes. A link to the other file does not count.
pub fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (ma, mb) = (a.symlink_metadata()?, b.symlink_metadata()?);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (ma.dev(), ma.ino()) == (mb.dev(), mb.ino()) {
            return Ok(false);
        }
    }
    if !ma.is_file() || !mb.is_file() || ma.len() != mb.len() {
        return Ok(false);
    }
    let (no, n) = (AtomicBool::new(false), AtomicU64::new(0));
    Ok(hash_all(a, &no, &n)? == hash_all(b, &no, &n)?)
}

/// Personal files worth comparing. Skips app internals, where identical files are normal and needed.
pub fn candidates(tree: &crate::scan::Tree, home: &Path) -> Vec<PathBuf> {
    const SKIP_DIRS: &[&str] = &[
        "Library",
        "node_modules",
        "target",
        "build",
        "venv",
        "site-packages",
        "Pods",
    ];
    const PACKAGES: &[&str] = &[
        "app",
        "photoslibrary",
        "musiclibrary",
        "bundle",
        "framework",
        "xcodeproj",
        "fcpbundle",
        "logicx",
    ];
    let Some(top) = tree.find(home) else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut stack = vec![top];
    while let Some(id) = stack.pop() {
        for c in tree.children(id) {
            let n = &tree.nodes[c as usize];
            let name = n.name.to_string_lossy();
            let ext = Path::new(&*n.name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            if n.kind == crate::list::Kind::Dir {
                if !name.starts_with('.')
                    && !SKIP_DIRS.contains(&&*name)
                    && !PACKAGES.contains(&ext)
                {
                    stack.push(c);
                }
            } else if n.kind == crate::list::Kind::File && !n.cloud && n.size > 0 {
                out.push(tree.path(c));
            }
        }
    }
    out
}
