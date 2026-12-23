//! Parallel disk scan into a compact tree whose totals are correct at every moment.
use crate::list::{Kind, list};
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
};

/// Files below this are folded into their folder, which keeps memory low on huge disks.
pub const BIG: u64 = 1 << 20;

pub struct Node {
    pub name: Box<OsStr>,
    pub parent: u32,
    /// Children are the contiguous range `first..first + len`.
    first: u32,
    len: u32,
    pub kind: Kind,
    pub size: u64,
    pub files: u64,
    /// The files too small to get their own node.
    pub small: u64,
    pub small_files: u32,
    pub mtime: i64,
    pub atime: i64,
    pub cloud: bool,
}

#[derive(Default)]
pub struct Tree {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
}

impl Tree {
    pub fn children(&self, id: u32) -> std::ops::Range<u32> {
        let n = &self.nodes[id as usize];
        n.first..n.first + n.len
    }

    pub fn path(&self, id: u32) -> PathBuf {
        let mut parts = Vec::new();
        let mut at = id;
        while at != 0 {
            parts.push(&self.nodes[at as usize].name);
            at = self.nodes[at as usize].parent;
        }
        let mut p = self.root.clone();
        p.extend(parts.iter().rev().map(|n| Path::new(&***n)));
        p
    }

    pub fn find(&self, path: &Path) -> Option<u32> {
        let mut at = 0;
        for part in path.strip_prefix(&self.root).ok()? {
            at = self
                .children(at)
                .find(|&c| &*self.nodes[c as usize].name == part)?;
        }
        Some(at)
    }

    /// Takes a removed item out of the totals. The empty node stays and is hidden by its zero size.
    pub fn remove(&mut self, path: &Path) {
        let Some(id) = self.find(path).filter(|&id| id != 0) else {
            return;
        };
        let (size, files) = (self.nodes[id as usize].size, self.nodes[id as usize].files);
        let mut stack = vec![id];
        while let Some(i) = stack.pop() {
            stack.extend(self.children(i));
            let n = &mut self.nodes[i as usize];
            (n.size, n.files, n.small, n.small_files) = (0, 0, 0, 0);
        }
        let mut at = self.nodes[id as usize].parent;
        loop {
            let n = &mut self.nodes[at as usize];
            n.size -= size;
            n.files -= files;
            if at == 0 {
                break;
            }
            at = n.parent;
        }
    }

    /// Adds a size measured later, e.g. a locked folder measured by the helper.
    pub fn add(&mut self, id: u32, size: u64, files: u64) {
        let mut at = id;
        loop {
            let n = &mut self.nodes[at as usize];
            n.size += size;
            n.files += files;
            if at == 0 {
                break;
            }
            at = n.parent;
        }
    }
}

pub struct Scan {
    tree: Mutex<Tree>,
    pub cancel: AtomicBool,
    pub done: AtomicBool,
    pub files: AtomicU64,
    /// Folders that could not be read, with the reason. Shown to the user, never dropped silently.
    pub unreadable: Mutex<Vec<(PathBuf, String)>>,
    seen_links: Mutex<HashSet<(u64, u64)>>,
    devices: Vec<u64>,
    /// Folders that show the same files a second time.
    skip: Vec<PathBuf>,
}

impl Scan {
    /// Prepares a scan; call [`Scan::run`] on a background thread.
    pub fn new(root: &Path) -> std::io::Result<Arc<Self>> {
        #[cfg(windows)]
        let root = crate::win::real(root, true)?;
        #[cfg(unix)]
        let root = std::fs::canonicalize(root)?;
        let mut devices = vec![list_dev(&root)?];
        #[allow(unused_mut)]
        let mut skip = vec![];
        #[cfg(target_os = "linux")]
        {
            let (same, twice) = crate::system::same_disk(&root);
            devices.extend(same.iter().filter_map(|p| list_dev(p).ok()));
            skip = twice;
        }
        if root == Path::new("/") {
            // macOS splits the startup disk in two volumes joined by firmlinks.
            devices.extend(list_dev(Path::new("/System/Volumes/Data")));
        }
        let top = Node {
            name: root.file_name().unwrap_or(OsStr::new("/")).into(),
            parent: 0,
            first: 0,
            len: 0,
            kind: Kind::Dir,
            size: 0,
            files: 0,
            small: 0,
            small_files: 0,
            mtime: 0,
            atime: 0,
            cloud: false,
        };
        Ok(Arc::new(Self {
            tree: Mutex::new(Tree {
                root,
                nodes: vec![top],
            }),
            cancel: false.into(),
            done: false.into(),
            files: 0.into(),
            unreadable: Mutex::default(),
            seen_links: Mutex::default(),
            devices,
            skip,
        }))
    }

    pub fn tree(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().unwrap()
    }

    pub fn run(&self) {
        let root = self.tree().root.clone();
        let pool = rayon::ThreadPoolBuilder::new()
            .stack_size(1 << 20)
            .build()
            .expect("start scan threads");
        pool.scope(|s| self.walk(s, root, 0));
        self.done.store(true, Relaxed);
    }

    fn walk<'s>(&'s self, s: &rayon::Scope<'s>, path: PathBuf, id: u32) {
        if self.cancel.load(Relaxed) {
            return;
        }
        // The Data volume was already reached through its firmlinks.
        if path == Path::new("/System/Volumes") || self.skip.contains(&path) {
            return;
        }
        let listing = match list(&path, false) {
            Ok(l) => l,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    self.unreadable.lock().unwrap().push((path, e.to_string()));
                }
                return;
            }
        };
        if !self.devices.contains(&listing.dev) {
            return; // another disk is mounted here
        }
        let (mut size, mut count, mut small, mut small_files) = (0, 0, 0, 0);
        let mut nodes = Vec::new();
        let mut dirs: Vec<(usize, OsString)> = Vec::new();
        for e in listing.entries {
            let is_dir = e.kind == Kind::Dir;
            let mut bytes = if is_dir { 0 } else { e.size };
            if !is_dir
                && e.links > 1
                && !self.seen_links.lock().unwrap().insert((listing.dev, e.ino))
            {
                bytes = 0; // same file, already counted under another name
            }
            if !is_dir {
                size += bytes;
                count += 1;
                if bytes < BIG {
                    small += bytes;
                    small_files += 1;
                    continue;
                }
            }
            if is_dir && !e.dataless {
                dirs.push((nodes.len(), e.name.clone()));
            }
            nodes.push(Node {
                name: e.name.into(),
                parent: id,
                first: 0,
                len: 0,
                kind: e.kind,
                size: bytes,
                files: !is_dir as u64,
                small: 0,
                small_files: 0,
                mtime: e.mtime,
                atime: e.atime,
                cloud: e.dataless,
            });
        }
        self.files.fetch_add(count, Relaxed);
        let first = {
            let mut t = self.tree();
            let first = t.nodes.len() as u32;
            let me = &mut t.nodes[id as usize];
            (me.first, me.len, me.small, me.small_files) =
                (first, nodes.len() as u32, small, small_files);
            t.nodes.append(&mut nodes);
            t.add(id, size, count);
            first
        };
        for (i, name) in dirs {
            let child = path.join(name);
            s.spawn(move |s| self.walk(s, child, first + i as u32));
        }
    }
}

fn list_dev(path: &Path) -> std::io::Result<u64> {
    #[cfg(unix)]
    return Ok(std::os::unix::fs::MetadataExt::dev(&std::fs::metadata(
        path,
    )?));
    #[cfg(windows)]
    crate::win::identity(path).map(|i| i.0)
}
