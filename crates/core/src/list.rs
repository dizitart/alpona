//! Lists one folder with sizes. macOS uses `getattrlistbulk`, which returns many entries per call.
use serde::{Deserialize, Serialize};
use std::{ffi::OsString, io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Dir,
    File,
    Other,
}

#[derive(Debug)]
pub struct Entry {
    pub name: OsString,
    pub kind: Kind,
    /// Bytes allocated on disk, not the apparent length.
    pub size: u64,
    /// Bytes a delete would free. Filled only when asked for; otherwise equals `size`.
    pub freed: u64,
    pub links: u32,
    pub dev: u64,
    pub ino: u64,
    pub mtime: i64,
    pub atime: i64,
    /// Content lives in the cloud. Never open one: reading it starts a download.
    pub dataless: bool,
}

pub struct Listing {
    /// The device the folder is really on (differs from the parent's at a mount point).
    pub dev: u64,
    pub entries: Vec<Entry>,
}

/// Tells the kernel that this process must never cause a cloud file to be downloaded.
pub fn forbid_cloud_downloads() {
    #[cfg(target_os = "macos")]
    unsafe {
        unsafe extern "C" {
            fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
        }
        // IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES, IOPOL_SCOPE_PROCESS, ..._OFF
        setiopolicy_np(3, 0, 1);
    }
}

#[cfg(target_os = "macos")]
pub fn list(path: &Path, want_freed: bool) -> io::Result<Listing> {
    match mac::list(path, want_freed) {
        // Some network and foreign file systems do not support the bulk call.
        Err(e) if matches!(e.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) => portable(path),
        r => r,
    }
}

#[cfg(not(target_os = "macos"))]
pub fn list(path: &Path, _want_freed: bool) -> io::Result<Listing> {
    portable(path)
}

fn portable(path: &Path) -> io::Result<Listing> {
    let mut entries = Vec::new();
    for e in std::fs::read_dir(path)? {
        let e = e?;
        let Ok(m) = std::fs::symlink_metadata(e.path()) else {
            continue;
        };
        let kind = if m.is_dir() {
            Kind::Dir
        } else if m.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        #[cfg(unix)]
        let (size, links, dev, ino) = {
            use std::os::unix::fs::MetadataExt;
            (m.blocks() * 512, m.nlink() as u32, m.dev(), m.ino())
        };
        // ponytail: Windows sizes are apparent lengths; use FileStandardInfo when M9 starts.
        #[cfg(not(unix))]
        let (size, links, dev, ino) = (m.len(), 1, 0, 0);
        let secs = |t: io::Result<std::time::SystemTime>| {
            t.ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64)
        };
        entries.push(Entry {
            name: e.file_name(),
            kind,
            size: if kind == Kind::Dir { 0 } else { size },
            freed: size,
            links,
            dev,
            ino,
            mtime: secs(m.modified()),
            atime: secs(m.accessed()),
            dataless: false,
        });
    }
    #[cfg(unix)]
    let dev = std::os::unix::fs::MetadataExt::dev(&std::fs::metadata(path)?);
    #[cfg(not(unix))]
    let dev = 0;
    Ok(Listing { dev, entries })
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::{
        cell::RefCell,
        ffi::OsStr,
        os::{
            fd::AsRawFd,
            unix::{
                ffi::OsStrExt,
                fs::{MetadataExt, OpenOptionsExt},
            },
        },
    };

    const NAME: u32 = 0x1;
    const DEVID: u32 = 0x2;
    const OBJTYPE: u32 = 0x8;
    const MODTIME: u32 = 0x400;
    const ACCTIME: u32 = 0x1000;
    const FLAGS: u32 = 0x40000;
    const FILEID: u32 = 0x0200_0000;
    const ERROR: u32 = 0x2000_0000;
    const RETURNED: u32 = 0x8000_0000;
    const F_LINKS: u32 = 0x1;
    const F_ALLOC: u32 = 0x4;
    const X_PRIVATE: u32 = 0x8;
    const OPT_EXTENDED: u64 = 0x20;
    const SF_DATALESS: u32 = 0x4000_0000;

    /// Reads packed attributes; every read is bounds-checked by the slice.
    struct Cur<'a>(&'a [u8], usize);
    impl Cur<'_> {
        fn u32(&mut self) -> u32 {
            let v = u32::from_ne_bytes(self.0[self.1..self.1 + 4].try_into().unwrap());
            self.1 += 4;
            v
        }
        fn u64(&mut self) -> u64 {
            let v = u64::from_ne_bytes(self.0[self.1..self.1 + 8].try_into().unwrap());
            self.1 += 8;
            v
        }
    }

    thread_local!(static BUF: RefCell<Vec<u8>> = RefCell::new(vec![0; 256 * 1024]));

    pub fn list(path: &Path, want_freed: bool) -> io::Result<Listing> {
        let dir = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        let dev = dir.metadata()?.dev();
        let mut want = libc::attrlist {
            bitmapcount: 5,
            reserved: 0,
            commonattr: RETURNED
                | ERROR
                | NAME
                | DEVID
                | OBJTYPE
                | MODTIME
                | ACCTIME
                | FLAGS
                | FILEID,
            volattr: 0,
            dirattr: 0,
            fileattr: F_LINKS | F_ALLOC,
            forkattr: if want_freed { X_PRIVATE } else { 0 },
        };
        let options = if want_freed { OPT_EXTENDED } else { 0 };
        let mut entries = Vec::new();
        BUF.with_borrow_mut(|buf| {
            loop {
                let n = unsafe {
                    libc::getattrlistbulk(
                        dir.as_raw_fd(),
                        (&raw mut want).cast(),
                        buf.as_mut_ptr().cast(),
                        buf.len(),
                        options,
                    )
                };
                if n < 0 {
                    return Err(io::Error::last_os_error());
                }
                if n == 0 {
                    return Ok(());
                }
                let mut at = 0;
                for _ in 0..n {
                    let len = u32::from_ne_bytes(buf[at..at + 4].try_into().unwrap()) as usize;
                    if let Some(e) = parse(&buf[at..at + len]) {
                        entries.push(e);
                    }
                    at += len;
                }
            }
        })?;
        Ok(Listing { dev, entries })
    }

    fn parse(rec: &[u8]) -> Option<Entry> {
        let mut c = Cur(rec, 4);
        let (common, _vol, _dir, file, fork) = (c.u32(), c.u32(), c.u32(), c.u32(), c.u32());
        if common & ERROR != 0 && c.u32() != 0 {
            return None;
        }
        let name = if common & NAME != 0 {
            let base = c.1;
            let (off, len) = (c.u32() as i32, c.u32() as usize);
            let start = (base as i64 + off as i64) as usize;
            OsStr::from_bytes(&rec[start..start + len.saturating_sub(1)]).to_owned()
        } else {
            return None;
        };
        let dev = if common & DEVID != 0 {
            c.u32() as i32 as u64
        } else {
            0
        };
        let kind = match if common & OBJTYPE != 0 { c.u32() } else { 0 } {
            1 => Kind::File,
            2 => Kind::Dir,
            _ => Kind::Other,
        };
        let mut time = |bit| {
            if common & bit == 0 {
                return 0;
            }
            let secs = c.u64() as i64;
            c.u64();
            secs
        };
        let (mtime, atime) = (time(MODTIME), time(ACCTIME));
        let flags = if common & FLAGS != 0 { c.u32() } else { 0 };
        let ino = if common & FILEID != 0 { c.u64() } else { 0 };
        let links = if file & F_LINKS != 0 { c.u32() } else { 1 };
        let size = if file & F_ALLOC != 0 { c.u64() } else { 0 };
        let freed = if fork & X_PRIVATE != 0 { c.u64() } else { size };
        Some(Entry {
            name,
            kind,
            size,
            freed,
            links,
            dev,
            ino,
            mtime,
            atime,
            dataless: flags & SF_DATALESS != 0,
        })
    }
}
