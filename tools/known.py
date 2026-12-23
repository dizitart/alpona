#!/usr/bin/env python3
"""Builds rules/known/{macos,windows,linux}.tsv: which files belong to which app.

    tools/known.py <folder with the sources>        (--fetch downloads them there first)

Sources and licences are listed in rules/known/README.md. One line per app:
name <tab> key|key <tab> path <tab> path ... Keys are app names, bundle ids or uninstall ids reduced to
lower-case letters and digits, as `plain` in crates/core/src/apps.rs does. Nothing here is trusted
blindly: `keep` drops personal and shared folders, and the app checks protection again before removing.
"""
import collections, json, re, subprocess, sys, urllib.request, xml.etree.ElementTree as ET
from pathlib import Path

GIT = {
    "bleachbit": "https://github.com/bleachbit/bleachbit.git",
    "cleanerml": "https://github.com/bleachbit/cleanerml.git",
    "winapp2": "https://github.com/MoscaDotTo/Winapp2.git",
    "mackup": "https://github.com/lra/mackup.git",
    "xdg-ninja": "https://github.com/b3nj5m1n/xdg-ninja.git",
}
CASKS = "https://formulae.brew.sh/api/cask.json"
OUT = Path(__file__).resolve().parent.parent / "rules/known"

# Folders that many programs share. A path must name something below one of these.
ROOTS = {
    "macos": [f"{b}/Library/{d}" for b in ("~", "") for d in (
        "Application Scripts", "Application Support", "Application Support/CrashReporter", "Audio/Plug-Ins/HAL",
        "Application Support/com.apple.sharedfilelist/com.apple.LSSharedFileList.ApplicationRecentDocuments",
        "Caches", "Caches/com.apple.helpd/Generated", "Caches/com.crashlytics.data",
        "Caches/com.plausiblelabs.crashreporter.data", "Caches/SentryCrash", "Containers", "Cookies",
        "Group Containers", "HTTPStorages", "Input Methods", "Internet Plug-Ins", "LaunchAgents", "LaunchDaemons",
        "Logs", "Logs/DiagnosticReports", "PreferencePanes", "Preferences", "Preferences/ByHost",
        "PrivilegedHelperTools", "QuickLook", "Saved Application State", "Screen Savers", "Services",
        "SyncedPreferences", "WebKit")] + ["/Users/Shared"],
    "windows": ["~/AppData/Local", "~/AppData/Roaming", "~/AppData/LocalLow", "~/AppData/Local/Temp",
                "~/AppData/Local/VirtualStore", "~/AppData/Local/CrashDumps", "{programdata}"],
    "linux": ["~/.config", "~/.cache", "~/.local/share", "~/.local/state"],
}
# Dot files in the home folder count too, except these: keys, accounts, shells and shared places.
NEVER_DOT = set("""ssh gnupg gnupg2 netrc aws azure kube password-store pki putty config cache local trash bashrc
bash_profile bash_login bash_logout bash_history bash_aliases profile zshrc zshenv zprofile zlogin zlogout zsh_history
zsh_sessions inputrc gitconfig gitignore gitignore_global git-credentials hgrc ds_store cfusertextencoding fonts
themes icons xinitrc xprofile xresources xsession xauthority iceauthority dbus mozilla dotfiles bin env
env.local op 1password bitwarden vault-token pgpass my.cnf npmrc pypirc cargo rustup nvm pyenv rbenv sdkman gem
gradle m2 docker java dotnet nuget npm yarn node python_history kde kde4 gnome gnome2 gtkrc-2.0
var pam_environment editorconfig curlrc wgetrc tool-versions awsvault okta-aws cert rnd s3cfg boto msmtprc mbsyncrc
offlineimaprc macosx terminfo aliases gconf gnome* nix-channels nix-defexpr nix-profile xcompose xdefaults xmodmap
sudo_as_admin_successful xsession-errors xsessionrc xserverrc cups hushlogin histfile zhistory terraform.d mime.types
mailcap erlang.cookie clasprc.json mylogin.cnf pg_service.conf""".split())
# Never offered, wherever they are: system parts and folders of a whole maker.
SHARED = set("""microsoft windows apple google adobe jetbrains mozilla intel nvidia amd java oracle sun common commonfiles
packages programs temp caches cache logs application applicationsupport preferences gnome kde kdeglobals gtk20 gtk30 gtk40
autostart applications mimeapps fontconfig dconf pulse systemd keyrings trash icons fonts mime steam games keychains
crashreporter crashdumps userdata default data unity unity3d electron python nodejs npm nuget dotnet elevateddiagnostics
packagecache connecteddevicesplatform virtualstore diagnosticreports mobiledocuments mobilesync sharedfilelist
containers groupcontainers thumbnails desktop documents downloads session settings user users program app apps software
client launcher tools updater setup installer profiles browser editor player cleaner""".split())


# Mackup also saves the settings of macOS and its own apps.
APPLE = ("macosx", "defaultkeybinding", "colorsync", "quicklook", "itunes-scripts", "mail", "terminal", "xcode",
         "apple-music")


def plain(s):
    return "".join(c for c in s.lower() if c.isalnum())


def literal(part):
    return len(re.sub(r"[^A-Za-z0-9]", "", part))


def below(path, system):
    """The parts of `path` below the deepest shared folder, or None when it is somewhere else."""
    best = None
    for r in ROOTS[system]:
        if path.lower().startswith(r.lower() + "/") and (best is None or len(r) > len(best)):
            best = r
    if best:
        return best, path[len(best) + 1:].split("/")
    m = re.match(r"~/(\.[^/]+)(/.*)?$", path)
    if m and m[1][1:].lower() not in NEVER_DOT and "*" not in m[1][:4]:
        return "~", path[2:].split("/")
    return None


def keep(path, system):
    if re.search(r"[\t|${}%\\\[\]]", path.replace("{programdata}", "")) or "//" in path or ".." in path:
        return None
    path = path.rstrip("/").replace("**", "*")
    while path.endswith("/*"):  # everything in it means the folder
        path = path[:-2]
    b = below(path, system)
    if not b:
        return None
    _, parts = b
    first = parts[0]
    if literal(first) < 3 or plain(first) in SHARED and len(parts) == 1:
        return None
    if plain(first) in SHARED and (literal(parts[1]) < 3 or plain(parts[1]) in SHARED):
        return None
    low = path.lower()
    if low.startswith("~/appdata/") and "/microsoft/windows" in low:
        return None
    # Parts of the system itself, whichever list they came from.
    if re.search(r"appdata/[^/]+/microsoft/|/packages/(microsoft|windows|nvidiacorp|realtek|intel|amd)|"
                 r"\{programdata\}/(microsoft|packages?\b|package cache|intel|realtek|nvidia|amd)|/clouddocs/|/fileprovider/|"
                 r"globalpreferences|contextstoreagent|/safari|/developer/|consentoptions|/keybindings/", low):
        return None
    if re.search(r"com\.apple\.(?!sharedfilelist|lssharedfilelist|helpd)", low) or "keychain" in low:
        return None
    if any(w in low for w in ("1password", "bitwarden", "keepass", "wallet", "electrum", "electron-cash",
                                "bitmonero", "monero", "bitcoin", "ethereum", "exodus", "ledger", "trezor", "/.chia",
                                "/.sparrow", "rclone", "gnupg")):
        return None  # passwords and money: only what the app itself is matched by
    return path


class Table:
    def __init__(self, system):
        self.system, self.apps = system, {}

    def add(self, name, keys, paths, source):
        keys = {k for k in map(plain, keys) if len(k) > 2 and k not in SHARED}
        paths = {p for p in (keep(p, self.system) for p in paths) if p}
        if keys and paths:
            a = self.apps.setdefault((source, plain(name)), [name, set(), set()])
            a[1] |= keys
            a[2] |= paths

    def write(self):
        # The same app from two sources, or two editions of it, share a key: they are one family.
        up = {}

        def find(x):
            while up.setdefault(x, x) != x:
                x = up[x]
            return x

        for _, keys, _ in self.apps.values():
            keys = sorted(keys)
            for k in keys[1:]:
                up[find(k)] = find(keys[0])
        family = {i: find(sorted(a[1])[0]) for i, a in self.apps.items()}
        # A folder that holds files of another family is a maker's folder: drop it.
        inside = collections.defaultdict(set)
        for i, a in self.apps.items():
            for p in a[2]:
                parts = p.lower().split("/")
                for n in range(2, len(parts)):
                    inside["/".join(parts[:n])].add(family[i])
        merged, dropped = {}, 0
        for i, (name, keys, paths) in self.apps.items():
            good = {p for p in paths if not inside[p.lower().rstrip("*")] - {family[i]}}
            dropped += len(paths) - len(good)
            m = merged.setdefault((family[i], tuple(sorted(keys))), [name, keys, set()])
            m[2] |= good
        lines = []
        for name, keys, paths in merged.values():
            # A folder makes the paths below it superfluous.
            paths = sorted(p for p in paths if not any(p.lower().startswith(q.lower() + "/") for q in paths))
            if paths:
                name = re.sub(r"\s+", " ", name).strip()
                lines.append("\t".join([name, "|".join(sorted(keys)), *paths]))
        lines.sort(key=str.lower)
        text = "\n".join(lines) + "\n"
        (OUT / f"{self.system}.tsv").write_text(text, encoding="utf-8")
        print(f"{self.system}: {len(lines)} apps, {text.count(chr(9)) - len(lines)} paths, "
              f"{len(text) // 1024} KB, {dropped} shared folders dropped")


def own_folder(paths, keys, system):
    """Cleaning lists name files deep in an app's folder. After an uninstall the folder itself is wanted,
    but only when its name is the app's: a maker's folder may hold other programs too."""
    want = {k for k in map(plain, keys) if len(k) > 2}
    for p in paths:
        b = below(p, system)
        if not b:
            continue
        root, parts = b
        for n, part in enumerate(parts[:3]):
            name = plain(part)
            # "Chrome", "Chrome Beta" or Google/Chrome for "Google Chrome"; never "Google" alone.
            if len(name) > 2 and any(name == k or len(k) > 4 and name.startswith(k) or plain("".join(parts[:n + 1])) == k
                                     for k in want):
                yield "/".join([root, *parts[:n + 1]])
                break


def casks(src, mac):
    many = lambda v: v if isinstance(v, list) else [v]
    for c in json.loads((src / "cask.json").read_text()):
        keys, paths = set(), set()
        for art in c["artifacts"]:
            for app in art.get("app") or []:
                if isinstance(app, str):
                    keys.add(Path(app).name.removesuffix(".app"))
            for kind in ("zap", "uninstall"):
                for step in art.get(kind) or []:
                    if not isinstance(step, dict):
                        continue
                    if kind == "uninstall":
                        keys.update(q for q in many(step.get("quit", [])) if "*" not in q)
                    paths.update(p for k in ("trash", "delete") for p in many(step.get(k, [])))
                    for label in many(step.get("launchctl", [])):
                        if not label.startswith("application."):
                            paths.update(f"{d}/{label}.plist" for d in
                                         ("~/Library/LaunchAgents", "/Library/LaunchAgents", "/Library/LaunchDaemons"))
        if not keys:  # no app: a font, driver or command
            continue
        mac.add((c["name"] or [c["token"]])[0], keys, {p for p in paths if isinstance(p, str)}, "cask")


def winapp2(src, win):
    text = (src / "winapp2/Winapp2.ini").read_text(encoding="utf-8-sig", errors="replace")
    env = {"%localappdata%": "~/AppData/Local", "%appdata%": "~/AppData/Roaming",
           "%locallowappdata%": "~/AppData/LocalLow", "%userprofile%": "~", "%commonappdata%": "{programdata}",
           "%programdata%": "{programdata}"}
    entries, titles = [], collections.defaultdict(list)
    for title, body in re.findall(r"^\[(.+?)\]\r?\n(.*?)(?=^\[|\Z)", text, re.S | re.M):
        # Browsers have some twenty entries each, "Thorium Cookies", "Thorium Logs": one app, found by one test.
        test = "\n".join(sorted(l for l in body.splitlines() if l.startswith("Detect")))
        entries.append((title, body, test))
        titles[test].append(title.removesuffix("*").strip().split())
    base = {}
    for test, t in titles.items():
        same = [w[0] for w in zip(*t) if len(set(w)) == 1]
        base[test] = " ".join(same) if test and len(t) > 1 and same else None
    for title, body, test in entries:
        name = base[test] or title.removesuffix("*").strip()
        keys, paths = {name}, []
        for line in body.splitlines():
            k, _, v = line.partition("=")
            if k.startswith("DetectFile") or k.startswith("FileKey"):
                p = v.split("|")[0].replace("\\", "/").rstrip("/")
                for a, b in env.items():
                    if p.lower().startswith(a):
                        paths.append(b + p[len(a):])
                if k.startswith("DetectFile"):
                    keys.add(p.split("/")[-1].strip("*"))
            elif k.startswith("Detect"):
                keys.add(v.split("|")[0].rstrip("\\").split("\\")[-1])
        keys = {k for k in keys if "*" not in k and "%" not in k and not re.fullmatch(r"[\d.]+", k)}
        win.add(name, keys, own_folder(paths, keys, "windows"), "winapp2")


def bleachbit(src, tables):
    files = [*(src / "bleachbit/cleaners").glob("*.xml"), *(src / "cleanerml/release").glob("*.xml")]
    env = {"windows": {"%localappdata%": "~/AppData/Local", "%appdata%": "~/AppData/Roaming",
                       "%locallowappdata%": "~/AppData/LocalLow", "%userprofile%": "~", "%programdata%": "{programdata}",
                       "%commonappdata%": "{programdata}"},
           "linux": {"$xdg_config_home": "~/.config", "$xdg_cache_home": "~/.cache", "$xdg_data_home": "~/.local/share",
                     "$xdg_state_home": "~/.local/state", "$home": "~"}, "macos": {"$home": "~"}}
    for f in files:
        root = ET.parse(f).getroot()
        name = root.findtext("label") or root.get("id")
        raw = [v.text or "" for v in root.iter("value")] + [a.get("path") or "" for a in root.iter("action")]
        keys = {name, root.get("id"), *(r.text or "" for r in root.iter("running") if r.get("type") == "exe")}
        keys = {k.removesuffix(".exe") for k in keys}
        for system, t in tables.items():
            paths = []
            for p in raw:
                p = p.replace("\\", "/")
                for a, b in env[system].items():
                    if p.lower().startswith(a):
                        p = b + p[len(a):]
                paths.append(p)
            t.add(name, keys, own_folder(paths, keys, system), "bleachbit")


def mackup(src, mac, linux):
    for f in sorted((src / "mackup/src/mackup/applications").glob("*.cfg")):
        if f.stem in APPLE:
            continue
        section, name, paths = "", f.stem, []
        for line in f.read_text().splitlines():
            line = line.strip()
            if line.startswith("["):
                section = line
            elif section == "[application]" and line.startswith("name"):
                name = line.split("=", 1)[1].strip()
            elif section == "[configuration_files]" and line:
                paths.append("~/" + line)
            elif section == "[xdg_configuration_files]" and line:
                paths.append("~/.config/" + line)
        for system, t in (("macos", mac), ("linux", linux)):
            folders = set(own_folder(paths, {name, f.stem}, system))
            t.add(name, {name, f.stem}, [*folders, *(p for p in paths if not any(p.startswith(d + "/") for d in folders))],
                  "mackup")


def xdg_ninja(src, linux):
    for f in sorted((src / "xdg-ninja/programs").glob("*.json")):
        d = json.loads(f.read_text())
        linux.add(d["name"], {d["name"]}, [x["path"].replace("$HOME", "~") for x in d["files"]], "xdg-ninja")


def main():
    src = Path(next(a for a in sys.argv[1:] if not a.startswith("--")))
    if "--fetch" in sys.argv:
        src.mkdir(parents=True, exist_ok=True)
        jobs = [subprocess.Popen(["git", "clone", "-q", "--depth", "1", url, str(src / d)])
                for d, url in GIT.items() if not (src / d).exists()]
        urllib.request.urlretrieve(CASKS, src / "cask.json")
        assert not any(j.wait() for j in jobs), "a source could not be fetched"
    mac, win, linux = (Table(s) for s in ("macos", "windows", "linux"))
    casks(src, mac)
    winapp2(src, win)
    bleachbit(src, {"macos": mac, "windows": win, "linux": linux})
    mackup(src, mac, linux)
    xdg_ninja(src, linux)
    for t in (mac, win, linux):
        t.write()


main()
