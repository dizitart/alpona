//! Space on a Mac's startup disk that no folder shows: purgeable files, snapshots, system volumes.
use crate::system::Task;
use std::process::Command;

pub struct Space {
    /// Bytes macOS says it can give back. `None` when it does not answer.
    pub purgeable: Option<u64>,
    pub snapshots: Vec<String>,
    /// Name, what it is for, bytes.
    pub system: Vec<(&'static str, &'static str, u64)>,
}

/// Reads only.
pub fn look() -> Space {
    Space {
        purgeable: purgeable(),
        snapshots: snapshots(),
        system: system_volumes(),
    }
}

/// Local Time Machine snapshots, which hold space that no folder shows.
pub fn snapshots() -> Vec<String> {
    String::from_utf8_lossy(&run("/usr/bin/tmutil", &["listlocalsnapshots", "/"]))
        .lines()
        .filter(|l| l.starts_with("com.apple.TimeMachine"))
        .map(str::to_owned)
        .collect()
}

pub fn snapshot_task() -> Task {
    Task {
        name: "Remove local Time Machine snapshots",
        why: "Frees space held by snapshots on this disk. Backups on your backup disk stay.",
        command: "/usr/bin/tmutil deletelocalsnapshots /",
        admin: true,
    }
}

fn run(program: &str, args: &[&str]) -> Vec<u8> {
    Command::new(program)
        .args(args)
        .output()
        .map(|o| o.stdout)
        .unwrap_or_default()
}

/// Volumes that share the startup disk but are never shown as folders.
fn system_volumes() -> Vec<(&'static str, &'static str, u64)> {
    let dict = |out: Vec<u8>| plist::from_bytes::<plist::Dictionary>(&out).ok();
    let Some(id) = dict(run("/usr/sbin/diskutil", &["info", "-plist", "/"]))
        .and_then(|d| Some(d.get("APFSContainerReference")?.as_string()?.to_owned()))
    else {
        return vec![];
    };
    dict(run("/usr/sbin/diskutil", &["apfs", "list", "-plist", &id]))
        .map(|d| parse_volumes(&d))
        .unwrap_or_default()
}

fn parse_volumes(d: &plist::Dictionary) -> Vec<(&'static str, &'static str, u64)> {
    const KNOWN: &[(&str, &str, &str)] = &[
        (
            "Preboot",
            "Startup files",
            "Starts the Mac and holds parts of macOS.",
        ),
        (
            "VM",
            "Memory on disk",
            "Used when memory is full. Shrinks after a restart.",
        ),
        ("Recovery", "Recovery", "Repairs or reinstalls macOS."),
        ("Update", "macOS updates", "Used while an update installs."),
    ];
    let mut out: Vec<_> = (|| {
        let c = d.get("Containers")?.as_array()?.first()?.as_dictionary()?;
        Some(c.get("Volumes")?.as_array()?.iter().filter_map(|v| {
            let v = v.as_dictionary()?;
            let role = v.get("Roles")?.as_array()?.first()?.as_string()?;
            let k = KNOWN.iter().find(|k| k.0 == role)?;
            Some((k.1, k.2, v.get("CapacityInUse")?.as_unsigned_integer()?))
        }))
    })()
    .into_iter()
    .flatten()
    .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v.2));
    out
}

// macOS has no public call for purgeable space, so this uses the one Apple's own storage settings
// rely on. It is looked up at run time: if a macOS update drops it, the app only says so.
// Tried against an empty disk image before use; see ARCHITECTURE.md.
#[cfg(target_os = "macos")]
mod cache_delete {
    use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSString, ns_string};
    use std::ffi::{CStr, c_void};

    /// 4 asks for everything macOS can make or download again.
    const URGENCY: i32 = 4;

    pub fn symbol(name: &CStr) -> Option<*mut c_void> {
        const LIB: &CStr = c"/System/Library/PrivateFrameworks/CacheDelete.framework/CacheDelete";
        let p = unsafe {
            let lib = libc::dlopen(LIB.as_ptr(), libc::RTLD_LAZY);
            if lib.is_null() {
                return None;
            }
            libc::dlsym(lib, name.as_ptr())
        };
        (!p.is_null()).then_some(p)
    }

    pub fn request(amount: u64) -> objc2::rc::Retained<NSDictionary<NSString, NSObject>> {
        let (urgency, amount) = (NSNumber::new_i32(URGENCY), NSNumber::new_u64(amount));
        NSDictionary::from_slices::<NSString>(
            &[
                ns_string!("CACHE_DELETE_VOLUME"),
                ns_string!("CACHE_DELETE_URGENCY"),
                ns_string!("CACHE_DELETE_AMOUNT"),
            ],
            &[ns_string!("/"), &**urgency, &**amount],
        )
    }
}

#[cfg(not(target_os = "macos"))]
fn purgeable() -> Option<u64> {
    None
}
#[cfg(target_os = "macos")]
fn purgeable() -> Option<u64> {
    use objc2::rc::Retained;
    use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSString, ns_string};
    type Copy = unsafe extern "C" fn(
        *const NSDictionary<NSString, NSObject>,
    ) -> *mut NSDictionary<NSString, NSObject>;
    let f = cache_delete::symbol(c"CacheDeleteCopyPurgeableSpaceWithInfo")?;
    let answer = unsafe {
        let f = std::mem::transmute::<*mut std::ffi::c_void, Copy>(f);
        Retained::from_raw(f(&*cache_delete::request(0)))?
    };
    let n = answer.objectForKey(ns_string!("CACHE_DELETE_AMOUNT"))?;
    Some(n.downcast_ref::<NSNumber>()?.as_u64())
}

#[cfg(not(target_os = "macos"))]
pub fn purge(_: u64) -> Result<String, String> {
    Err("Only macOS has purgeable space".into())
}
/// Asks macOS to give back up to `bytes`. macOS chooses the files; Alpona names none.
#[cfg(target_os = "macos")]
pub fn purge(bytes: u64) -> Result<String, String> {
    use crate::system::volume;
    use objc2_foundation::{NSDictionary, NSObject, NSString};
    use std::{path::Path, sync::mpsc, time::Duration};
    type Purge = unsafe extern "C" fn(
        *const NSDictionary<NSString, NSObject>,
        *const block2::Block<dyn Fn(*const NSObject)>,
    );
    let f = cache_delete::symbol(c"CacheDeletePurgeSpaceWithInfo")
        .ok_or("This version of macOS does not offer this")?;
    let free = || volume(Path::new("/")).map(|v| v.free).unwrap_or(0);
    let before = free();
    let (tx, rx) = mpsc::channel();
    let done = block2::RcBlock::new(move |_: *const NSObject| {
        let _ = tx.send(());
    });
    unsafe {
        let f = std::mem::transmute::<*mut std::ffi::c_void, Purge>(f);
        f(&*cache_delete::request(bytes), &*done);
    }
    rx.recv_timeout(Duration::from_secs(600))
        .map_err(|_| "macOS did not finish within 10 minutes. It may still be working.")?;
    Ok(match free().saturating_sub(before) {
        n if n < 1_000_000 => {
            "macOS kept everything. It frees this space by itself when the disk gets full.".into()
        }
        n => format!("Freed {}.", crate::human(n)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_system_volumes() {
        let xml = r#"<plist version="1.0"><dict><key>Containers</key><array><dict><key>Volumes</key><array>
            <dict><key>Roles</key><array><string>Data</string></array><key>CapacityInUse</key><integer>900</integer></dict>
            <dict><key>Roles</key><array/><key>CapacityInUse</key><integer>800</integer></dict>
            <dict><key>Roles</key><array><string>VM</string></array><key>CapacityInUse</key><integer>5</integer></dict>
            <dict><key>Roles</key><array><string>Preboot</string></array><key>CapacityInUse</key><integer>7</integer></dict>
        </array></dict></array></dict></plist>"#;
        let v = parse_volumes(&plist::from_bytes(xml.as_bytes()).unwrap());
        let got: Vec<_> = v.iter().map(|v| (v.0, v.2)).collect();
        assert_eq!(got, [("Startup files", 7), ("Memory on disk", 5)]);
    }

    /// Only asks; frees nothing.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_answers() {
        assert!(purgeable().is_some());
    }
}
