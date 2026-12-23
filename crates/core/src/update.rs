//! Finds a newer release on GitHub and puts it in the place of this copy, only when asked to.
//! Moves and removes nothing but Alpona's own program, its download and the folder it unpacks into.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Where people get a new version by hand.
pub const PAGE: &str = "https://github.com/dizitart/alpona/releases/latest";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Tests of a packaged app build it with another address; a finished app cannot be pointed elsewhere.
const FEED: &str = match option_env!("ALPONA_TEST_FEED") {
    Some(url) => url,
    None => "https://api.github.com/repos/dizitart/alpona/releases/latest",
};

/// How this copy was installed, which decides what can replace it.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// The Microsoft Store updates its own copies.
    Store,
    /// A Mac app in a folder this user may change.
    Bundle(PathBuf),
    /// Put there by our Windows installer.
    Setup,
    /// A single program in a folder this user may change.
    Program(PathBuf),
    /// Installed by the package manager; replacing it asks for an administrator password.
    Deb,
    Rpm,
    /// Nothing that can be replaced from here: a portable copy, a read-only place, a developer build.
    ByHand,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    /// The file for this copy: name, address, size and SHA-256. `None`: get it by hand.
    pub file: Option<(String, String, u64, String)>,
}

pub fn kind() -> Kind {
    let Ok(exe) = std::env::current_exe().map(crate::true_path) else {
        return Kind::ByHand;
    };
    let Some(dir) = exe.parent() else {
        return Kind::ByHand;
    };
    if cfg!(target_os = "macos") {
        return match exe.ancestors().nth(3) {
            Some(app)
                if app.extension().is_some_and(|x| x == "app")
                    && app.parent().is_some_and(writable) =>
            {
                Kind::Bundle(app.into())
            }
            _ => Kind::ByHand,
        };
    }
    if cfg!(windows) {
        return if from_store() {
            Kind::Store
        } else if dir.join("unins000.exe").exists() {
            Kind::Setup
        } else {
            Kind::ByHand
        };
    }
    let owned = |tool: &str, ask: &str| {
        Command::new(tool)
            .arg(ask)
            .arg(&exe)
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if exe == Path::new("/usr/bin/alpona") {
        if owned("dpkg", "-S") {
            return Kind::Deb;
        }
        if owned("rpm", "-qf") {
            return Kind::Rpm;
        }
    }
    // A build folder is a developer's, not an installed copy.
    if writable(dir) && !dir.join("alpona.d").exists() {
        Kind::Program(exe)
    } else {
        Kind::ByHand
    }
}

/// Whether this runs as an installed Windows package, which only the Store gives out.
fn from_store() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::ERROR_INSUFFICIENT_BUFFER,
            Storage::Packaging::Appx::GetCurrentPackageFullName,
        };
        let mut length = 0;
        // With no room for the name the answer is "too small" for a package and "no package" otherwise.
        unsafe {
            GetCurrentPackageFullName(&mut length, std::ptr::null_mut())
                == ERROR_INSUFFICIENT_BUFFER
        }
    }
    #[cfg(unix)]
    false
}

#[cfg(unix)]
fn writable(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(dir.as_os_str().as_bytes())
        .is_ok_and(|p| unsafe { libc::access(p.as_ptr(), libc::W_OK) } == 0)
}
#[cfg(windows)]
fn writable(_: &Path) -> bool {
    false
}

/// The name `packaging/` gives the file for this kind of copy on this processor.
fn file_name(kind: &Kind, v: &str) -> Option<String> {
    let arm = cfg!(target_arch = "aarch64");
    let cpu = if arm { "aarch64" } else { "x86_64" };
    Some(match kind {
        Kind::Bundle(_) => format!("alpona-{v}-macos.zip"),
        Kind::Setup => format!(
            "alpona-{v}-windows-{}-setup.exe",
            if arm { "arm64" } else { "x64" }
        ),
        Kind::Program(_) => format!("alpona-{v}-linux-{cpu}.tar.gz"),
        Kind::Deb => format!("alpona_{v}_{}.deb", if arm { "arm64" } else { "amd64" }),
        Kind::Rpm => format!("alpona-{v}-1.{cpu}.rpm"),
        Kind::Store | Kind::ByHand => return None,
    })
}

/// `None` for anything but plain `1.2.3`, so a tag from the network can never be more than numbers.
fn parts(v: &str) -> Option<[u32; 3]> {
    let n: Vec<u32> = v
        .split('.')
        .map(|x| x.parse().ok())
        .collect::<Option<_>>()?;
    n.try_into().ok()
}

fn curl() -> Command {
    // By full path on Windows, where the folder a program was started from is searched first.
    let mut c = Command::new(if cfg!(windows) {
        r"C:\Windows\System32\curl.exe"
    } else {
        "curl"
    });
    let test = option_env!("ALPONA_TEST_FEED").is_some();
    let https = if test { "=http,https" } else { "=https" };
    c.args(["-sSL", "--proto", https, "--proto-redir", https])
        .args(["--connect-timeout", "15"])
        .stdin(Stdio::null());
    quiet(&mut c);
    c
}

/// Without this a black console window flashes up on Windows.
fn quiet(_c: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(_c, 0x0800_0000);
}

/// Asks GitHub for the newest release. `None`: this is it.
pub fn check(kind: &Kind) -> Result<Option<Update>, String> {
    let out = curl()
        .args(["--max-time", "30", "-w", "\n%{http_code}", FEED])
        .output()
        .map_err(|e| format!("curl could not be started: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("GitHub could not be reached. {}", why.trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or_default();
    match code {
        "200" => newer(
            &serde_json::from_str(body).map_err(|e| e.to_string())?,
            kind,
            VERSION,
        ),
        "404" => Ok(None), // nothing is published
        _ => Err(format!(
            "GitHub answered with error {code}. Try again later."
        )),
    }
}

fn newer(release: &Value, kind: &Kind, have: &str) -> Result<Option<Update>, String> {
    let tag = release["tag_name"].as_str().unwrap_or_default();
    let version = tag.trim_start_matches('v').to_owned();
    let found = parts(&version).ok_or("The newest release has no readable version.")?;
    if Some(found) <= parts(have) {
        return Ok(None);
    }
    let name = file_name(kind, &version);
    let file = release["assets"].as_array().and_then(|all| {
        let a = all.iter().find(|a| a["name"].as_str() == name.as_deref())?;
        // Without a checksum the file cannot be checked, so it is not offered.
        let sha = a["digest"].as_str()?.strip_prefix("sha256:")?;
        let url = a["browser_download_url"].as_str()?;
        Some((name.clone()?, url.into(), a["size"].as_u64()?, sha.into()))
    });
    Ok(Some(Update { version, file }))
}

/// The folder for downloads. On Windows the installer still runs after we quit, so its file goes where
/// Windows cleans up; elsewhere the file is removed when it has been used.
pub fn folder(data: &Path) -> PathBuf {
    if cfg!(windows) {
        std::env::temp_dir().join("alpona-update")
    } else {
        data.join("update")
    }
}

/// Fetches the file and checks it against the SHA-256 GitHub lists for it.
pub fn download(u: &Update, folder: &Path) -> Result<PathBuf, String> {
    let (name, url, _, sha) = u.file.as_ref().ok_or("There is no file for this copy.")?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let to = folder.join(name);
    let out = curl()
        .args(["-f", "--speed-limit", "1000", "--speed-time", "60", "-o"])
        .arg(&to)
        .arg(url)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("The download stopped. {}", why.trim()));
    }
    let data = std::fs::read(&to).map_err(|e| e.to_string())?;
    let got: String = Sha256::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !got.eq_ignore_ascii_case(sha) {
        let _ = std::fs::write(&to, b""); // never leave a file that failed the check
        return Err(
            "The download does not match its published checksum, so it was not used.".into(),
        );
    }
    Ok(to)
}

/// $1 download, $2 app, $3 version. The old app comes back if the new one cannot take its place.
#[cfg(target_os = "macos")]
const SWAP: &str = r#"
fail() { echo "$1" >&2; exit 1; }
work=$(mktemp -d "$(dirname "$2")/.alpona-update.XXXXXX") || fail "This folder cannot be changed."
trap '[ -d "$2" ] && rm -rf "$work"' EXIT
new=$work/new/Alpona.app
/usr/bin/ditto -x -k "$1" "$work/new" && /usr/bin/codesign --verify --strict "$new" || fail "The new version is damaged."
[ "$("$new/Contents/MacOS/alpona" --version)" = "alpona $3" ] || fail "The new version does not start on this Mac."
mv "$2" "$work/old" || fail "macOS did not allow replacing the app."
mv "$new" "$2" || { mv "$work/old" "$2"; fail "macOS did not allow replacing the app."; }
rm -f "$1"
"#;
#[cfg(all(unix, not(target_os = "macos")))]
const SWAP: &str = r#"
fail() { echo "$1" >&2; exit 1; }
new=$(mktemp "$(dirname "$2")/.alpona-update.XXXXXX") || fail "This folder cannot be changed."
trap 'rm -f "$new"' EXIT
tar -xzOf "$1" usr/bin/alpona > "$new" && chmod 755 "$new" || fail "The new version is damaged."
[ "$("$new" --version)" = "alpona $3" ] || fail "The new version does not start on this computer."
mv -f "$new" "$2" || fail "The program could not be replaced."
rm -f "$1"
"#;

/// Replaces this copy. On Windows the installer does it once this program has quit, and opens Alpona again.
#[cfg(windows)]
pub fn install(_: &Kind, file: &Path, _: &str) -> Result<(), String> {
    Command::new(file)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/UPDATE=1"])
        .spawn()
        .map(drop)
        .map_err(|e| format!("The installer could not be started: {e}"))
}

#[cfg(unix)]
pub fn install(kind: &Kind, file: &Path, version: &str) -> Result<(), String> {
    let mut c = match kind {
        #[cfg(target_os = "macos")]
        Kind::Bundle(at) => swap(file, at, version),
        #[cfg(not(target_os = "macos"))]
        Kind::Program(at) => swap(file, at, version),
        Kind::Deb => {
            let mut c = Command::new("pkexec");
            c.args(["/usr/bin/apt-get", "install", "-y"]).arg(file);
            c
        }
        Kind::Rpm => {
            let mut c = Command::new("pkexec");
            // Newer rpm refuses a package without a signature. Its checksum has just been compared.
            c.args(["/usr/bin/rpm", "-U", "--nosignature"]).arg(file);
            c
        }
        _ => return Err("This copy cannot replace itself.".into()),
    };
    let out = c.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        if matches!(kind, Kind::Deb | Kind::Rpm) {
            let _ = std::fs::remove_file(file);
        }
        return Ok(());
    }
    // pkexec: 126 is a closed password window, 127 no permission.
    if matches!(kind, Kind::Deb | Kind::Rpm) && matches!(out.status.code(), Some(126 | 127)) {
        return Err("Not updated: no administrator password was given.".into());
    }
    let why = String::from_utf8_lossy(&out.stderr);
    Err(why
        .trim()
        .lines()
        .last()
        .unwrap_or("The update failed.")
        .into())
}

#[cfg(unix)]
fn swap(file: &Path, at: &Path, version: &str) -> Command {
    let mut c = Command::new("/bin/sh");
    c.args(["-c", SWAP, "sh"]).arg(file).arg(at).arg(version);
    c
}

/// Opens the new version as soon as this one has quit; the caller quits. The Windows installer does this itself.
pub fn reopen_after_quit(_kind: &Kind) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("/bin/sh");
        c.arg("-c")
            .arg(r#"while kill -0 "$1" 2>/dev/null; do sleep 0.1; done; shift; exec "$@""#)
            .args(["sh", &std::process::id().to_string()]);
        match _kind {
            Kind::Bundle(app) => c.arg("/usr/bin/open").arg(app),
            Kind::Program(exe) => c.arg(exe),
            _ => c.arg("/usr/bin/alpona"),
        };
        // Its own group: macOS ends what is left of an app's group when the app quits.
        let _ = c
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_release_with_a_checksum_is_offered() {
        let kind = Kind::Deb;
        let name = file_name(&kind, "0.10.0").unwrap();
        let release = |tag: &str, digest: Value| {
            serde_json::json!({"tag_name": tag, "assets": [
            {"name": "alpona-0.10.0-other.zip", "size": 1, "digest": "sha256:00", "browser_download_url": "x"},
            {"name": name, "size": 7, "digest": digest, "browser_download_url": "https://example.org/f"}]})
        };
        let good = release("v0.10.0", "sha256:ab".into());
        let u = newer(&good, &kind, "0.9.9").unwrap().unwrap();
        assert_eq!(u.version, "0.10.0");
        let file = (name.clone(), "https://example.org/f".into(), 7, "ab".into());
        assert_eq!(u.file, Some(file));
        // The same or an older release, or one with no usable version.
        assert_eq!(newer(&good, &kind, "0.10.0"), Ok(None));
        assert_eq!(newer(&good, &kind, "1.0.0"), Ok(None));
        for tag in ["v0.11.0-beta", "v../../x", ""] {
            assert!(newer(&release(tag, Value::Null), &kind, "0.9.9").is_err());
        }
        // No checksum, or a copy that cannot replace itself: told about, not downloaded.
        let bare = newer(&release("v0.10.0", Value::Null), &kind, "0.9.9");
        assert_eq!(bare.unwrap().unwrap().file, None);
        let by_hand = newer(&good, &Kind::ByHand, "0.9.9").unwrap().unwrap();
        assert_eq!(by_hand.file, None);
    }

    /// A stand-in for the installed program and for a release of it.
    #[cfg(unix)]
    #[test]
    fn a_bad_update_leaves_the_old_program() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let t = crate::true_path(std::env::temp_dir())
            .join(format!("alpona-update-{}", std::process::id()));
        let mac = cfg!(target_os = "macos");
        let inner = if mac {
            "Alpona.app/Contents/MacOS/alpona"
        } else {
            "usr/bin/alpona"
        };
        let program = |root: &Path, version: &str| {
            let p = root.join(inner);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, format!("#!/bin/sh\necho alpona {version}\n")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let run = |line: &str| {
            let ok = Command::new("/bin/sh")
                .args(["-c", line])
                .current_dir(&t)
                .status();
            assert!(ok.unwrap().success(), "{line}");
        };
        program(&t.join("here"), "0.1.0");
        program(&t.join("next"), "0.2.0");
        let at = t.join("here").join(if mac { "Alpona.app" } else { inner });
        let kind = if mac {
            Kind::Bundle(at.clone())
        } else {
            Kind::Program(at)
        };
        let pack = || {
            if mac {
                fs::write(t.join("next/Alpona.app/Contents/Info.plist"), "<plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>alpona</string><key>CFBundleIdentifier</key><string>org.example.a</string></dict></plist>").unwrap();
                run(
                    "codesign -f -s - next/Alpona.app 2>/dev/null; ditto -c -k --keepParent next/Alpona.app f",
                );
            } else {
                run("tar -C next -czf f usr");
            }
        };
        let now = || {
            let out = Command::new(t.join("here").join(inner)).output().unwrap();
            String::from_utf8(out.stdout).unwrap()
        };
        let f = t.join("f");
        fs::write(&f, b"not an archive").unwrap();
        assert!(install(&kind, &f, "0.2.0").is_err());
        pack();
        assert!(
            install(&kind, &f, "0.3.0").is_err(),
            "another version than announced"
        );
        assert_eq!(now(), "alpona 0.1.0\n");
        install(&kind, &f, "0.2.0").unwrap();
        assert_eq!(now(), "alpona 0.2.0\n");
        // Nothing is left beside it, and the download is gone.
        assert!(!f.exists());
        let beside = |d: &Path| fs::read_dir(d).unwrap().count();
        assert_eq!(beside(t.join("here").join(inner).parent().unwrap()), 1);
        assert_eq!(beside(&t.join("here")), 1);
        fs::remove_dir_all(&t).unwrap();
    }
}
