//! The Windows calls the engine needs, kept in one place because they are all unsafe.
use crate::list::{Entry, Kind, Listing};
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Storage::FileSystem::*,
    System::{Diagnostics::ToolHelp::*, Pipes::*, Threading::*},
    UI::{
        Shell::*,
        WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO},
    },
};

const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
/// Open the thing itself: folders too, and links without following them.
const ITSELF: u32 = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

/// `C:\x` in the form that has no length limit and takes every name literally.
fn long(p: &Path) -> Vec<u16> {
    let b = p.as_os_str().as_encoded_bytes();
    if b.get(1) == Some(&b':') && matches!(b.get(2), Some(b'\\' | b'/')) {
        // In this form "/" is not a separator, and no Windows name can hold one.
        let slashes = p.as_os_str().encode_wide();
        let slashes = slashes.map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c });
        r"\\?\".encode_utf16().chain(slashes).chain([0]).collect()
    } else {
        wide(p)
    }
}

fn ok(r: i32) -> io::Result<()> {
    if r != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn open(path: &Path, access: u32, share: u32, flags: u32) -> io::Result<OwnedHandle> {
    let p = long(path);
    let h = unsafe {
        CreateFileW(
            p.as_ptr(),
            access,
            share,
            null(),
            OPEN_EXISTING,
            flags,
            null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}

fn facts(h: &OwnedHandle) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut i = unsafe { std::mem::zeroed() };
    ok(unsafe { GetFileInformationByHandle(h.as_raw_handle(), &mut i) })?;
    Ok(i)
}

fn id_of(i: &BY_HANDLE_FILE_INFORMATION) -> (u64, u64) {
    (
        i.dwVolumeSerialNumber as u64,
        (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64,
    )
}

/// Volume and file number. NTFS never gives a number twice, so a replaced file is noticed.
pub fn identity(path: &Path) -> io::Result<(u64, u64)> {
    let h = open(path, FILE_READ_ATTRIBUTES, SHARE_ALL, ITSELF)?;
    Ok(id_of(&facts(&h)?))
}

/// The one true spelling of a path: folders on the way are resolved, the last part is not followed.
pub fn real(path: &Path, follow: bool) -> io::Result<PathBuf> {
    let flags = if follow {
        FILE_FLAG_BACKUP_SEMANTICS
    } else {
        ITSELF
    };
    let h = open(path, FILE_READ_ATTRIBUTES, SHARE_ALL, flags)?;
    let mut buf = vec![0u16; 32768];
    let n = unsafe {
        GetFinalPathNameByHandleW(h.as_raw_handle(), buf.as_mut_ptr(), buf.len() as u32, 0)
    } as usize;
    if n == 0 || n >= buf.len() {
        return Err(io::Error::last_os_error());
    }
    let s = OsString::from_wide(&buf[..n]);
    // Only a drive path is shortened; a network path keeps its prefix and is refused later.
    let b = s.as_encoded_bytes();
    if b.starts_with(br"\\?\") && b.get(5) == Some(&b':') {
        return Ok(PathBuf::from(OsString::from_wide(&buf[4..n])));
    }
    Ok(PathBuf::from(s))
}

/// Windows would refuse this without an administrator.
pub fn needs_admin(path: &Path) -> bool {
    open(path, DELETE, SHARE_ALL, ITSELF)
        .is_err_and(|e| e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32))
}

/// Lists a folder with sizes on disk, many entries per call.
pub fn list(path: &Path, want_freed: bool) -> io::Result<Listing> {
    let h = open(
        path,
        FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES,
        SHARE_ALL,
        ITSELF,
    )?;
    let dev = facts(&h)?.dwVolumeSerialNumber as u64;
    let mut buf = vec![0u64; 8192]; // 64 KB, aligned as the entries need
    let size = (buf.len() * 8) as u32;
    let mut entries = Vec::new();
    loop {
        let r = unsafe {
            GetFileInformationByHandleEx(
                h.as_raw_handle(),
                FileIdBothDirectoryInfo,
                buf.as_mut_ptr().cast(),
                size,
            )
        };
        if r == 0 {
            let e = io::Error::last_os_error();
            return match e.raw_os_error().map(|c| c as u32) {
                Some(ERROR_NO_MORE_FILES | ERROR_FILE_NOT_FOUND) => Ok(Listing { dev, entries }),
                _ => Err(e),
            };
        }
        let mut at = buf.as_ptr().cast::<u8>();
        loop {
            // The entry is 8-byte aligned and its name lies inside the buffer the system filled.
            let (e, name) = unsafe {
                let e = at.cast::<FILE_ID_BOTH_DIR_INFO>();
                let name = std::slice::from_raw_parts(
                    (&raw const (*e).FileName).cast::<u16>(),
                    (*e).FileNameLength as usize / 2,
                );
                (&*e, OsString::from_wide(name))
            };
            if name != "." && name != ".." {
                entries.push(entry(path, e, name, dev, want_freed));
            }
            if e.NextEntryOffset == 0 {
                break;
            }
            at = unsafe { at.add(e.NextEntryOffset as usize) };
        }
    }
}

fn entry(dir: &Path, e: &FILE_ID_BOTH_DIR_INFO, name: OsString, dev: u64, links: bool) -> Entry {
    const NAME_SURROGATE: u32 = 0x2000_0000; // junctions, links and mounted volumes
    const IN_CLOUD: u32 = FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_OFFLINE;
    let a = e.FileAttributes;
    let kind = if a & FILE_ATTRIBUTE_REPARSE_POINT != 0 && e.EaSize & NAME_SURROGATE != 0 {
        Kind::Other
    } else if a & FILE_ATTRIBUTE_DIRECTORY != 0 {
        Kind::Dir
    } else {
        Kind::File
    };
    // 100 ns steps since 1601.
    let secs = |t: i64| t / 10_000_000 - 11_644_473_600;
    let size = if kind == Kind::Dir {
        0
    } else {
        e.AllocationSize as u64
    };
    // A listing does not tell the number of hard links. Asking costs one open per file, so only
    // the exact measurement does; a plain scan gets "maybe" and compares file numbers instead.
    let links = match kind {
        Kind::File if links => open(&dir.join(&name), FILE_READ_ATTRIBUTES, SHARE_ALL, ITSELF)
            .and_then(|h| facts(&h))
            .map_or(1, |i| i.nNumberOfLinks),
        Kind::File => 2,
        _ => 1,
    };
    Entry {
        name,
        kind,
        size,
        freed: size,
        links,
        dev,
        ino: e.FileId as u64,
        mtime: secs(e.LastWriteTime),
        atime: secs(e.LastAccessTime),
        dataless: a & IN_CLOUD != 0,
    }
}

/// Deletes exactly the reviewed item. Every folder stays open without sharing "delete" while its
/// content goes, so Windows itself blocks swapping or moving it, or any folder above it.
pub fn remove(path: &Path, id: (u64, u64)) -> io::Result<()> {
    let h = open_to_delete(path)?;
    let i = facts(&h)?;
    if id_of(&i) != id {
        return Err(io::Error::other("Changed since the review; scan again"));
    }
    remove_open(path, h, &i)
}

fn open_to_delete(path: &Path) -> io::Result<OwnedHandle> {
    open(
        path,
        DELETE | FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        ITSELF,
    )
}

fn remove_open(path: &Path, h: OwnedHandle, i: &BY_HANDLE_FILE_INFORMATION) -> io::Result<()> {
    if i.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        // A junction lists the folder it points to, so ask what kind of folder this is first.
        let link = i.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            && std::fs::symlink_metadata(path)?.is_symlink();
        if !link {
            for e in list(path, false)?.entries {
                let p = path.join(&e.name);
                let c = open_to_delete(&p)?;
                let ci = facts(&c)?;
                if ci.dwVolumeSerialNumber != i.dwVolumeSerialNumber {
                    return Err(io::Error::other(
                        "Another disk is mounted inside this folder",
                    ));
                }
                remove_open(&p, c, &ci)?;
            }
        }
    }
    let raw = h.as_raw_handle();
    let new = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_FLAG_DELETE
            | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
            | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
    };
    let old = FILE_DISPOSITION_INFO { DeleteFile: true };
    let set = |class, p: *const std::ffi::c_void, len: usize| {
        ok(unsafe { SetFileInformationByHandle(raw, class, p, len as u32) })
    };
    // File systems other than NTFS know only the old request.
    set(
        FileDispositionInfoEx,
        (&raw const new).cast(),
        size_of_val(&new),
    )
    .or_else(|_| {
        set(
            FileDispositionInfo,
            (&raw const old).cast(),
            size_of_val(&old),
        )
    })
}

/// Moves without ever replacing an existing file.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    ok(unsafe { MoveFileExW(long(from).as_ptr(), long(to).as_ptr(), 0) })
}

/// Moves an item to the Recycle Bin and returns where it went, found by its file number.
pub fn recycle(path: &Path, id: (u64, u64)) -> io::Result<Option<PathBuf>> {
    let mut from = wide(path);
    from.push(0); // the list of paths ends with an empty one
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    // Windows still asks when an item is too big for the bin and would be deleted for good.
    op.fFlags =
        (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING)
            as u16;
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted != 0 {
        return Err(io::Error::other(format!(
            "Windows did not move it to the Recycle Bin ({r})"
        )));
    }
    let bin = path
        .ancestors()
        .last()
        .map(|root| root.join("$Recycle.Bin"))
        .ok_or_else(|| io::Error::other("The path cannot be used"))?;
    // It is in the bin by now. Not finding it only means Alpona cannot put it back itself.
    Ok(std::fs::read_dir(bin)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| std::fs::read_dir(d.path()).ok())
        .flat_map(Iterator::flatten)
        .map(|e| e.path())
        .find(|p| identity(p).is_ok_and(|i| i == id)))
}

/// Drive letters with a disk behind them.
pub fn drives() -> Vec<PathBuf> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & 1 << i != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|d| {
            const REMOVABLE: u32 = 2;
            const FIXED: u32 = 3;
            matches!(
                unsafe { GetDriveTypeW(wide(d).as_ptr()) },
                REMOVABLE | FIXED
            )
        })
        .map(PathBuf::from)
        .collect()
}

/// The name shown in Explorer, for the root of a drive.
pub fn label(root: &Path) -> Option<String> {
    let mut buf = [0u16; 261];
    ok(unsafe {
        GetVolumeInformationW(
            wide(root).as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            0,
        )
    })
    .ok()?;
    let n = buf.iter().position(|c| *c == 0)?;
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

/// Total and free bytes.
pub fn space(path: &Path) -> io::Result<(u64, u64)> {
    let (mut free, mut total) = (0, 0);
    ok(unsafe { GetDiskFreeSpaceExW(long(path).as_ptr(), &mut free, &mut total, null_mut()) })?;
    Ok((total, free))
}

/// File names of running programs.
pub fn programs() -> Vec<String> {
    let mut v = Vec::new();
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return v;
        }
        let h = OwnedHandle::from_raw_handle(h);
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of_val(&e) as u32;
        let mut more = Process32FirstW(h.as_raw_handle(), &mut e);
        while more != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            v.push(String::from_utf16_lossy(&e.szExeFile[..n]));
            more = Process32NextW(h.as_raw_handle(), &mut e);
        }
    }
    v
}

/// Starts a program through the shell, which shows the administrator prompt when one is needed.
fn start(program: &str, args: &str, admin: bool, hidden: bool) -> io::Result<OwnedHandle> {
    let (file, args, verb) = (wide(program), wide(args), wide("runas"));
    let mut i: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    i.cbSize = size_of_val(&i) as u32;
    i.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    i.lpVerb = if admin { verb.as_ptr() } else { null() };
    i.lpFile = file.as_ptr();
    i.lpParameters = args.as_ptr();
    i.nShow = i32::from(!hidden); // SW_HIDE or SW_SHOWNORMAL
    ok(unsafe { ShellExecuteExW(&mut i) })?;
    if i.hProcess.is_null() {
        return Err(io::Error::other("Windows did not start it"));
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(i.hProcess) })
}

fn wait(process: &OwnedHandle) -> u32 {
    let mut code = 0;
    unsafe {
        WaitForSingleObject(process.as_raw_handle(), INFINITE);
        GetExitCodeProcess(process.as_raw_handle(), &mut code);
    }
    code
}

/// Runs an app's own uninstaller, visible to the user, and waits for it.
pub fn run(program: &str, args: &str) -> Result<u32, String> {
    let p = start(program, args, false, false).map_err(|e| e.to_string())?;
    Ok(wait(&p))
}

/// Lets the command line print into the console it was started from.
pub fn use_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// One icon of a program or `.ico` file, as a BMP with transparency.
pub fn icon(file: &Path, index: i32) -> Option<Vec<u8>> {
    const SIDE: i32 = 96;
    // The file's own check keeps Windows from looking for a bare name in other folders.
    if !file.is_absolute() || !file.is_file() {
        return None;
    }
    let mut icon = null_mut();
    let r = unsafe {
        SHDefExtractIconW(
            wide(file).as_ptr(),
            index,
            0,
            &mut icon,
            null_mut(),
            SIDE as u32,
        )
    };
    if r != 0 || icon.is_null() {
        return None;
    }
    let head = BITMAPV4HEADER {
        bV4Size: size_of::<BITMAPV4HEADER>() as u32,
        bV4Width: SIDE,
        bV4Height: SIDE,
        bV4Planes: 1,
        bV4BitCount: 32,
        bV4V4Compression: BI_BITFIELDS,
        bV4RedMask: 0xff0000,
        bV4GreenMask: 0xff00,
        bV4BlueMask: 0xff,
        bV4AlphaMask: 0xff000000,
        ..Default::default()
    };
    let pixels = |b: HBITMAP| {
        let mut v = vec![0u8; (SIDE * SIDE * 4) as usize];
        // Windows writes into the header it is given.
        let mut h = head;
        let n = unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let to = (&raw mut h).cast();
            let n = GetDIBits(
                dc,
                b,
                0,
                SIDE as u32,
                v.as_mut_ptr().cast(),
                to,
                DIB_RGB_COLORS,
            );
            DeleteDC(dc);
            n
        };
        (n == SIDE).then_some(v)
    };
    let mut parts = ICONINFO::default();
    let got = unsafe { GetIconInfo(icon, &mut parts) } != 0;
    let (color, mask) = (pixels(parts.hbmColor), pixels(parts.hbmMask));
    unsafe {
        if got {
            DeleteObject(parts.hbmColor);
            DeleteObject(parts.hbmMask);
        }
        DestroyIcon(icon);
    }
    let mut color = color?;
    // Old icons have no transparency of their own; the mask is white where nothing shows.
    if color.chunks(4).all(|p| p[3] == 0) {
        for (p, m) in color.chunks_mut(4).zip(mask?.chunks(4)) {
            p[3] = !m[0];
        }
    }
    let start = 14 + size_of::<BITMAPV4HEADER>() as u32;
    let mut out = b"BM".to_vec();
    for n in [start + color.len() as u32, 0, start] {
        out.extend(n.to_le_bytes());
    }
    let h = (&raw const head).cast::<u8>();
    out.extend(unsafe { std::slice::from_raw_parts(h, size_of::<BITMAPV4HEADER>()) });
    out.extend(color);
    Some(out)
}

/// "Animation effects" is off in the accessibility settings.
pub fn reduced_motion() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut on = 1i32;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    on == 0
}

/// "Text size" in the accessibility settings; 1 is normal.
pub fn text_scale() -> f32 {
    windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Accessibility")
        .and_then(|k| k.get_u32("TextScaleFactor"))
        .map_or(1., |percent| percent as f32 / 100.)
}

const PIPE: &str = r"\\.\pipe\alpona-";

/// Runs this program as administrator. Its answer comes back through a pipe, because an elevated
/// program has no output its caller can read, and it must not write files where the user could
/// plant a link.
pub fn elevated(verb: &str, file: &Path, hash: &str) -> Result<String, String> {
    let e = |e: io::Error| e.to_string();
    let name = format!("{PIPE}{}-{}", std::process::id(), &hash[..16]);
    let server = unsafe {
        CreateNamedPipeW(
            wide(&name).as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            65536,
            0,
            null(),
        )
    };
    if server == INVALID_HANDLE_VALUE {
        return Err(e(io::Error::last_os_error()));
    }
    let server = unsafe { OwnedHandle::from_raw_handle(server) };
    let exe = std::env::current_exe().map_err(e)?;
    // Windows paths cannot contain quotes, so quoting them is enough.
    let args = format!("__admin {verb} \"{}\" {hash} \"{name}\"", file.display());
    let process = start(&exe.to_string_lossy(), &args, true, true).map_err(|x| {
        if x.raw_os_error() == Some(ERROR_CANCELLED as i32) {
            "Cancelled".into()
        } else {
            e(x)
        }
    })?;
    // If the helper ends without connecting, connect here so that the read below ends too.
    std::thread::spawn(move || {
        wait(&process);
        let _ = std::fs::OpenOptions::new().write(true).open(name);
    });
    unsafe { ConnectNamedPipe(server.as_raw_handle(), null_mut()) };
    let mut text = String::new();
    let read = std::fs::File::from(server).read_to_string(&mut text);
    match text.split_once('\n') {
        Some(("ok", t)) => Ok(t.to_owned()),
        Some(("no", t)) => Err(t.to_owned()),
        _ => Err(read
            .err()
            .map_or("The administrator step ended early".into(), e)),
    }
}

/// The elevated side of [`elevated`].
pub fn answer(pipe: &str, r: &Result<String, String>) -> Result<(), String> {
    if !pipe.starts_with(PIPE) {
        return Err("Unknown answer address".into());
    }
    let (word, text) = match r {
        Ok(t) => ("ok", t),
        Err(t) => ("no", t),
    };
    std::fs::OpenOptions::new()
        .write(true)
        .open(pipe)
        .and_then(|mut f| write!(f, "{word}\n{text}"))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_travel_through_the_pipe() {
        assert!(answer(r"C:\file", &Ok(String::new())).is_err());
        assert!(drives().iter().any(|d| space(d).is_ok_and(|s| s.0 > 0)));
        assert!(!programs().is_empty());
    }
}
