//! The window: state, background work and actions. Pages are drawn in `pages`.
use crate::{cli, map};
use alpona_core::clean::Action;
use alpona_core::{
    apps::{self, App as Installed, Startup},
    clean::*,
    dupes, human,
    list::Kind,
    rules::{self, Found},
    scan::{Scan, Tree},
    space::{self, Space},
    system::{self, Volume},
    update::{self, Update},
};
use gpui::{prelude::*, *};
use std::{
    cell::Cell,
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

mod pages;
mod scene;
mod search;
#[cfg(feature = "shots")]
pub mod shots;
#[cfg(test)]
mod tests;

actions!(
    alpona,
    [
        Quit,
        Hide,
        HideOthers,
        Minimise,
        CloseWindow,
        NextStop,
        PrevStop,
        Look,
        Larger,
        Smaller,
        NormalSize,
        Cut,
        Copy,
        Paste,
        SelectAll,
        OpenMenu
    ]
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Map,
    Smart,
    Large,
    Dupes,
    Apps,
    Startup,
    Care,
    History,
}

pub const PAGES: [(Page, &str); 8] = [
    (Page::Map, "Disk map"),
    (Page::Smart, "Smart Scan"),
    (Page::Large, "Large and old"),
    (Page::Dupes, "Duplicates"),
    (Page::Apps, "Apps"),
    (Page::Startup, "Startup items"),
    (Page::Care, "Maintenance"),
    (Page::History, "History"),
];

/// A line of the map's menu.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Open,
    Tick,
    Look,
    Show,
    Copy,
}

/// Work that runs away from the window's thread.
#[derive(Default)]
pub enum Load<T> {
    #[default]
    None,
    Busy,
    Ready(T),
}
impl<T> Load<T> {
    pub fn get(&self) -> Option<&T> {
        if let Load::Ready(t) = self {
            Some(t)
        } else {
            None
        }
    }
}

pub struct Review {
    pub plan: Load<Plan>,
    pub running: bool,
    pub done: Arc<AtomicU64>,
    pub outcomes: Option<Vec<Outcome>>,
}

pub struct Big {
    pub path: PathBuf,
    pub size: u64,
    /// The later of last opened and last changed.
    pub used: i64,
}

const MAC: bool = cfg!(target_os = "macos");
const WINDOWS: bool = cfg!(windows);
/// What this system calls things.
const TRASH: &str = if WINDOWS { "Recycle Bin" } else { "Trash" };
const COMPUTER: &str = if MAC {
    "Mac"
} else if WINDOWS {
    "PC"
} else {
    "computer"
};

/// The smallest window that shows everything at the normal text size.
const LEAST: (f32, f32) = (940., 620.);
const ZOOMS: [f32; 6] = [1., 1.1, 1.25, 1.5, 1.75, 2.];

/// Names an uninstall in `Ui::task`.
const REMOVE: &str = "Uninstall";
/// Where the search for a new version stands.
#[derive(Clone, PartialEq)]
enum News {
    None,
    Looking,
    Newest,
    Found(Update),
    /// Downloading and putting it in place.
    Working(Update),
    /// In place; it runs after a restart.
    Ready(String),
    Failed(String),
}

/// Names the purge job in `Ui::task`.
const PURGE: &str = "Purgeable space";

pub struct Ui {
    home: PathBuf,
    data: PathBuf,
    focus: FocusHandle,
    search_focus: FocusHandle,
    /// The review sheet. Tab stays inside it while it is open.
    sheet_focus: FocusHandle,
    page: Page,
    /// The page before this one, and when this one opened: colours glide between them.
    from: Page,
    entered: Instant,
    born: Instant,
    /// This window is in front. Nothing moves by itself otherwise.
    active: bool,
    room: Size<Pixels>,
    /// The text size asked for, and the one that fits this window.
    zoom_wish: f32,
    zoomed: f32,
    /// While set, nothing in this window can change the user's files. Updating Alpona itself still works.
    dry: bool,
    news: News,
    /// How this copy was installed.
    kind: update::Kind,
    /// Windows: the checked installer, started when the user restarts.
    setup: Option<PathBuf>,
    /// Look for a new version whenever the app opens.
    look: bool,
    access: bool,
    still: bool,
    volumes: Vec<Volume>,
    scan: Option<Arc<Scan>>,
    scanned: Option<Volume>,
    started: Instant,
    at: u32,
    rows: Vec<u32>,
    cursor: usize,
    list: UniformListScrollHandle,
    query: String,
    edit: search::Edit,
    /// The menu of one map item: where it opened, the item, and the marked line.
    menu: Option<(Point<Pixels>, u32, usize)>,
    arcs: Rc<Vec<map::Arc>>,
    hover: Option<map::What>,
    hover_seen: Option<map::What>,
    hover_at: Instant,
    zoom: Option<(map::Zoom, Instant)>,
    map_bounds: Rc<Cell<Bounds<Pixels>>>,
    picked: BTreeMap<PathBuf, (Pick, u64)>,
    junk: Load<Vec<Found>>,
    open_rules: HashSet<String>,
    large: Vec<Big>,
    min_size: u64,
    min_days: i64,
    dupes: Load<Vec<dupes::Group>>,
    dupes_stop: Arc<AtomicBool>,
    dupes_read: Arc<AtomicU64>,
    apps: Load<Vec<Installed>>,
    icons: Vec<Option<Arc<Image>>>,
    app: Option<usize>,
    /// The app that was just removed; `parts` then shows what it left behind.
    gone: Option<Installed>,
    /// The app on show is running, so none of its files may be chosen.
    app_busy: bool,
    parts: Load<Vec<(Pick, u64)>>,
    startup: Load<Vec<Startup>>,
    space: Load<Space>,
    task: Option<(&'static str, Load<Result<String, String>>)>,
    history: Vec<Record>,
    /// For each line of the history: the item can still go back.
    can_return: Vec<bool>,
    review: Option<Review>,
    note: Option<String>,
}

pub fn open() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.bind_keys(keys());
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.set_menus([
            Menu::new("Alpona").items([
                MenuItem::action("Hide Alpona", Hide),
                MenuItem::action("Hide Others", HideOthers),
                MenuItem::separator(),
                MenuItem::action("Quit Alpona", Quit),
            ]),
            Menu::new("Edit").items([
                MenuItem::os_action("Cut", Cut, OsAction::Cut),
                MenuItem::os_action("Copy", Copy, OsAction::Copy),
                MenuItem::os_action("Paste", Paste, OsAction::Paste),
                MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            ]),
            Menu::new("View").items([
                MenuItem::action("Larger Text", Larger),
                MenuItem::action("Smaller Text", Smaller),
                MenuItem::action("Normal Text Size", NormalSize),
            ]),
            Menu::new("Window").items([
                MenuItem::action("Minimise", Minimise),
                MenuItem::action("Close", CloseWindow),
            ]),
        ]);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(1180.), px(780.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Alpona".into()),
                    appears_transparent: MAC,
                    traffic_light_position: Some(point(px(16.), px(18.))),
                }),
                app_id: Some("alpona".into()),
                ..Default::default()
            },
            |window, cx| {
                // Without a graphics card every frame is drawn by the processor: over two cores in a VM.
                let slow = window.gpu_specs().is_some_and(|g| g.is_software_emulated);
                cx.set_reduce_motion(slow || reduced_motion());
                let ui = cx.new(|cx| Ui::new(alpona_core::home(), cli::data_dir(), window, cx));
                ui.update(cx, |ui, cx| {
                    ui.follow_window(window, cx);
                    ui.make_room(window, cx);
                    if ui.look {
                        ui.look_for_update(false, cx);
                    }
                });
                ui
            },
        )
        .detach();
        cx.activate(true);
    });
}

fn keys() -> Vec<KeyBinding> {
    let (quit, look) = if MAC {
        ("cmd-q", "cmd-y")
    } else {
        ("ctrl-q", "ctrl-y")
    };
    let mut keys = vec![
        KeyBinding::new(quit, Quit, None),
        KeyBinding::new("tab", NextStop, None),
        KeyBinding::new("shift-tab", PrevStop, None),
        KeyBinding::new(look, Look, None),
    ];
    let field = Some("Search");
    let k = |mac, other| if MAC { mac } else { other };
    keys.extend([
        KeyBinding::new(k("cmd-=", "ctrl-="), Larger, None),
        KeyBinding::new(k("cmd-+", "ctrl-+"), Larger, None),
        // How that arrives from a US keyboard.
        KeyBinding::new(k("cmd-shift-=", "ctrl-shift-="), Larger, None),
        KeyBinding::new(k("cmd--", "ctrl--"), Smaller, None),
        KeyBinding::new(k("cmd-0", "ctrl-0"), NormalSize, None),
        KeyBinding::new(k("cmd-x", "ctrl-x"), Cut, field),
        KeyBinding::new(k("cmd-c", "ctrl-c"), Copy, field),
        KeyBinding::new(k("cmd-v", "ctrl-v"), Paste, field),
        KeyBinding::new(k("cmd-a", "ctrl-a"), SelectAll, field),
        KeyBinding::new("shift-f10", OpenMenu, None),
        KeyBinding::new("menu", OpenMenu, None),
    ]);
    if MAC {
        keys.extend([
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimise, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
        ]);
    }
    keys
}

/// The text size chosen for the whole system. macOS has none for apps like this one.
fn text_scale() -> f32 {
    #[cfg(windows)]
    return alpona_core::win::text_scale();
    #[cfg(unix)]
    {
        if MAC {
            return 1.;
        }
        let args = ["get", "org.gnome.desktop.interface", "text-scaling-factor"];
        let out = std::process::Command::new("/usr/bin/gsettings")
            .args(args)
            .output();
        out.ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
            .unwrap_or(1.)
    }
}

fn reduced_motion() -> bool {
    #[cfg(windows)]
    return alpona_core::win::reduced_motion();
    #[cfg(unix)]
    {
        let (program, args, reduced): (_, &[&str], &[u8]) = if MAC {
            let a = &["read", "com.apple.universalaccess", "reduceMotion"];
            ("/usr/bin/defaults", a, b"1")
        } else {
            let a = &["get", "org.gnome.desktop.interface", "enable-animations"];
            ("/usr/bin/gsettings", a, b"false")
        };
        let out = std::process::Command::new(program).args(args).output();
        out.is_ok_and(|o| o.stdout.starts_with(reduced))
    }
}

/// A part of a Mac app. The app breaks without it; the Apps page removes the whole.
fn in_app(p: &Path) -> bool {
    MAC && p
        .ancestors()
        .skip(1)
        .any(|a| a.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
}

impl Ui {
    pub fn new(home: PathBuf, data: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let zoom = std::fs::read_to_string(data.join("text-size"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or_else(text_scale)
            .clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        // A pressed button often vanishes with what it did; without this no key would work after it.
        cx.on_focus_lost(window, |ui, window, cx| window.focus(&ui.focus, cx))
            .detach();
        Self {
            dry: !data.join("dry-run-off").exists(),
            news: News::None,
            kind: update::kind(),
            setup: None,
            look: !data.join("update-check-off").exists(),
            access: system::full_disk_access(),
            still: cx.reduce_motion() || reduced_motion(),
            volumes: system::volumes(),
            history: vec![],
            can_return: vec![],
            home,
            data,
            focus,
            search_focus: cx.focus_handle(),
            sheet_focus: cx.focus_handle(),
            page: Page::Map,
            from: Page::Map,
            entered: Instant::now(),
            born: Instant::now(),
            active: true,
            room: Size::default(),
            zoom_wish: zoom,
            zoomed: 1.,
            scan: None,
            scanned: None,
            started: Instant::now(),
            at: 0,
            rows: vec![],
            cursor: 0,
            list: UniformListScrollHandle::new(),
            query: String::new(),
            edit: search::Edit::default(),
            menu: None,
            arcs: Rc::default(),
            hover: None,
            hover_seen: None,
            hover_at: Instant::now(),
            zoom: None,
            map_bounds: Rc::default(),
            picked: BTreeMap::new(),
            junk: Load::None,
            open_rules: HashSet::new(),
            large: vec![],
            min_size: 50_000_000,
            min_days: 0,
            dupes: Load::None,
            dupes_stop: Arc::default(),
            dupes_read: Arc::default(),
            apps: Load::None,
            icons: vec![],
            app: None,
            gone: None,
            app_busy: false,
            parts: Load::None,
            startup: Load::None,
            space: Load::None,
            task: None,
            review: None,
            note: None,
        }
    }

    /// The wanted text size, or less if the window has no room for it.
    fn fitting(&self) -> f32 {
        let (w, h) = (f32::from(self.room.width), f32::from(self.room.height));
        self.zoom_wish.min(w / LEAST.0).min(h / LEAST.1).max(1.)
    }

    /// Makes the window large enough for the text, as far as the screen goes.
    fn make_room(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(screen) = window.display(cx).map(|d| d.visible_bounds().size) else {
            return;
        };
        let now = window.viewport_size();
        let want = size(
            now.width
                .max(px(LEAST.0 * self.zoom_wish))
                .min(screen.width),
            now.height
                .max(px(LEAST.1 * self.zoom_wish))
                .min(screen.height),
        );
        if want.width > now.width || want.height > now.height {
            window.resize(want);
        }
    }

    /// One step larger (1), smaller (-1) or back to normal (0).
    fn set_zoom(&mut self, step: i32, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.zoom_wish;
        self.zoom_wish = match step {
            0 => 1.,
            1.. => ZOOMS.into_iter().find(|z| *z > now + 0.01).unwrap_or(now),
            _ => ZOOMS
                .into_iter()
                .rev()
                .find(|z| *z < now - 0.01)
                .unwrap_or(1.),
        };
        let saved = std::fs::create_dir_all(&self.data)
            .and_then(|()| std::fs::write(self.data.join("text-size"), self.zoom_wish.to_string()));
        if let Err(e) = saved {
            self.note = Some(format!("This choice lasts until you quit: {e}"));
        }
        self.make_room(window, cx);
        cx.notify();
    }

    fn follow_window(&self, window: &mut Window, cx: &mut Context<Self>) {
        // Full Disk Access is granted in System Settings, so look again on return.
        cx.observe_window_activation(window, |ui, _, cx| {
            ui.access = system::full_disk_access();
            cx.notify();
        })
        .detach();
    }

    /// Runs `work` in the background, then `then` here.
    fn later<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let job = cx.background_spawn(async move { work() });
        cx.spawn(async move |ui, cx| {
            let t = job.await;
            ui.update(cx, |ui, cx| {
                then(ui, t, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ------------------------------------------------------------ scanning

    fn scan_volume(&mut self, v: Volume, cx: &mut Context<Self>) {
        self.stop_scan();
        let scan = match Scan::new(&v.path) {
            Ok(s) => s,
            Err(e) => {
                self.note = Some(format!("{} cannot be scanned: {e}", v.name));
                return cx.notify();
            }
        };
        self.scan = Some(scan.clone());
        self.scanned = Some(v);
        self.started = Instant::now();
        (self.at, self.cursor, self.hover) = (0, 0, None);
        self.query.clear();
        self.large.clear();
        self.relayout();
        let run = scan.clone();
        // Its own thread: the scan waits on its workers, and background tasks must not.
        std::thread::spawn(move || run.run());
        cx.spawn(async move |ui, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let done = scan.done.load(Relaxed);
                let go = ui.update(cx, |ui, cx| {
                    if !ui.scan.as_ref().is_some_and(|s| Arc::ptr_eq(s, &scan)) {
                        return false;
                    }
                    ui.relayout();
                    if done {
                        ui.scan_finished(cx);
                    }
                    cx.notify();
                    !done
                });
                if !go.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn scan_finished(&mut self, cx: &mut Context<Self>) {
        self.refresh_large();
        let Some(scan) = self.scan.clone() else {
            return;
        };
        self.look_at_space(cx);
        // Smart Scan ran beside the disk scan; build folders need the finished tree.
        if self.junk.get().is_some() {
            self.find_projects(scan, cx);
        }
    }

    fn stop_scan(&mut self) {
        if let Some(s) = &self.scan {
            s.cancel.store(true, Relaxed);
        }
    }

    fn scanning(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| !s.done.load(Relaxed))
    }

    /// The user stopped the scan, so its totals are too low.
    fn stopped(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| s.cancel.load(Relaxed))
    }

    /// Used space that the scan did not find. Known only for a whole disk that is fully scanned.
    fn hidden(&self, tree: &Tree) -> u64 {
        match (&self.scanned, self.scanning()) {
            (Some(v), false) if v.total > 0 && !self.stopped() => {
                (v.total - v.free).saturating_sub(tree.nodes[0].size)
            }
            _ => 0,
        }
    }

    fn relayout(&mut self) {
        // The tree may have changed under it.
        self.menu = None;
        let Some(scan) = &self.scan else { return };
        let tree = scan.tree();
        let hidden = if self.at == 0 { self.hidden(&tree) } else { 0 };
        let arcs = map::layout(&tree, self.at, hidden);
        self.rows = if self.query.is_empty() {
            map::sorted(&tree, self.at)
        } else {
            let q = self.query.to_lowercase();
            let mut v: Vec<u32> = (1..tree.nodes.len() as u32)
                .filter(|&i| {
                    tree.nodes[i as usize].size > 0
                        && tree.nodes[i as usize]
                            .name
                            .to_string_lossy()
                            .to_lowercase()
                            .contains(&q)
                })
                .collect();
            v.sort_by_key(|&c| std::cmp::Reverse(tree.nodes[c as usize].size));
            v.truncate(500);
            v
        };
        drop(tree);
        self.arcs = Rc::new(arcs);
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
    }

    fn go(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(scan) = self.scan.clone() else {
            return;
        };
        let (dir, up) = {
            let t = scan.tree();
            (
                t.nodes[id as usize].kind == Kind::Dir,
                t.nodes[self.at as usize].parent,
            )
        };
        if !dir || id == self.at {
            return;
        }
        let arc_of = |arcs: &[map::Arc], id| {
            arcs.iter()
                .find(|a| a.what == map::What::Node(id))
                .map(|a| (a.a0, a.a1))
        };
        let old = self.at;
        let into = arc_of(&self.arcs, id);
        self.at = id;
        (self.cursor, self.hover) = (0, None);
        self.query.clear();
        self.relayout();
        let span = if id == up {
            arc_of(&self.arcs, old).map(|s| (s, false))
        } else {
            into.map(|s| (s, true))
        };
        self.zoom = span.filter(|_| !self.still).map(|((a0, a1), into)| {
            (
                map::Zoom {
                    a0,
                    a1,
                    into,
                    t: 0.,
                },
                Instant::now(),
            )
        });
        if id == up {
            self.cursor = self.rows.iter().position(|&r| r == old).unwrap_or(0);
        }
        self.list
            .scroll_to_item(self.cursor, ScrollStrategy::Center);
        cx.notify();
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        let parent = self
            .scan
            .as_ref()
            .map(|s| s.tree().nodes[self.at as usize].parent);
        if let Some(p) = parent.filter(|_| self.at != 0) {
            self.go(p, cx);
        }
    }

    fn node_path(&self, id: u32) -> Option<(PathBuf, u64)> {
        let t = self.scan.as_ref()?.tree();
        Some((t.path(id), t.nodes[id as usize].size))
    }

    // ------------------------------------------------------------ choosing

    fn toggle(&mut self, pick: Pick, size: u64, cx: &mut Context<Self>) {
        if self.picked.remove(&pick.path).is_none() {
            if let Some(why) = protected(&pick.path, &self.home) {
                self.note = Some(format!("{} stays. {why}.", pick.path.display()));
            } else {
                self.picked.insert(pick.path.clone(), (pick, size));
            }
        }
        cx.notify();
    }

    fn toggle_node(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some((path, size)) = self.node_path(id) {
            self.toggle(Pick::chosen(path), size, cx);
        }
    }

    fn set_all(&mut self, picks: Vec<(Pick, u64)>, on: bool, cx: &mut Context<Self>) {
        for (p, size) in picks {
            if on {
                self.picked.insert(p.path.clone(), (p, size));
            } else {
                self.picked.remove(&p.path);
            }
        }
        cx.notify();
    }

    fn picked_size(&self) -> u64 {
        // An item inside another chosen folder must not count twice.
        let mut last: Option<&PathBuf> = None;
        let mut sum = 0;
        for (p, (_, size)) in &self.picked {
            if !last.is_some_and(|l| p.starts_with(l)) {
                sum += size;
                last = Some(p);
            }
        }
        sum
    }

    // ------------------------------------------------------------ review and clean

    fn start_review(&mut self, cx: &mut Context<Self>) {
        if self.picked.is_empty() || self.review.is_some() {
            return;
        }
        self.note = None;
        let groups = self.dupes.get();
        let picks: Vec<Pick> = self
            .picked
            .values()
            .map(|(p, _)| {
                // The copy to keep is the first one the user did not choose.
                let group = groups.and_then(|g| g.iter().find(|g| g.files.contains(&p.path)));
                let keep = group.map(|g| {
                    let other = g.files.iter().find(|f| !self.picked.contains_key(*f));
                    other
                        .or(g.files.iter().find(|f| **f != p.path))
                        .unwrap()
                        .clone()
                });
                Pick { keep, ..p.clone() }
            })
            .collect();
        self.review = Some(Review {
            plan: Load::Busy,
            running: false,
            done: Arc::default(),
            outcomes: None,
        });
        let home = self.home.clone();
        self.later(
            cx,
            move || Plan::build(picks, Action::Trash, &home),
            |ui, plan, _| {
                if let Some(r) = &mut ui.review {
                    r.plan = Load::Ready(plan);
                }
            },
        );
        cx.notify();
    }

    fn close_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.review.as_ref().is_some_and(|r| !r.running) {
            self.review = None;
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// The button in the review sheet. Permanent removal asks once more.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.review.as_ref().and_then(|r| r.plan.get()) else {
            return;
        };
        let gone = plan
            .items
            .iter()
            .filter(|i| i.action == Action::Delete)
            .count();
        if self.dry || gone == 0 {
            return self.run_review(cx);
        }
        let text = format!(
            "Delete {gone} {} permanently?",
            if gone == 1 { "item" } else { "items" }
        );
        let answer = window.prompt(
            PromptLevel::Warning,
            &text,
            Some(&format!(
                "They do not go to the {TRASH} and cannot be restored."
            )),
            &["Delete", "Cancel"],
            cx,
        );
        cx.spawn(async move |ui, cx| {
            if answer.await == Ok(0) {
                ui.update(cx, |ui, cx| ui.run_review(cx)).ok();
            }
        })
        .detach();
    }

    fn run_review(&mut self, cx: &mut Context<Self>) {
        let dry = self.dry;
        let Some(r) = self.review.as_mut().filter(|r| !r.running) else {
            return;
        };
        let Some(plan) = r.plan.get().cloned() else {
            return;
        };
        r.running = true;
        r.done.store(0, Relaxed);
        let (count, log) = (r.done.clone(), self.data.join("history.jsonl"));
        self.later(
            cx,
            move || {
                let progress = |n| count.store(n as u64, Relaxed);
                if dry {
                    execute(
                        &plan,
                        &Options {
                            dry: true,
                            admin: true,
                            log: None,
                        },
                        progress,
                    )
                    .map_err(|e| e.to_string())
                } else {
                    cli::run_plan(&plan, &log, progress)
                }
            },
            move |ui, out, cx| ui.review_done(out, dry, cx),
        );
        self.tick(cx);
        cx.notify();
    }

    /// Redraws while something in the background counts up.
    fn tick(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |ui, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let busy = ui.update(cx, |ui, cx| {
                    cx.notify();
                    ui.review.as_ref().is_some_and(|r| r.running) || matches!(ui.dupes, Load::Busy)
                });
                if !busy.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    fn review_done(
        &mut self,
        out: Result<Vec<Outcome>, String>,
        dry: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(r) = &mut self.review else { return };
        r.running = false;
        match out {
            Err(e) => self.note = Some(format!("Stopped: {e}")),
            Ok(v) => {
                r.outcomes = Some(v.clone());
                if !dry {
                    self.forget(
                        v.into_iter()
                            .filter(|o| o.status == Status::Done)
                            .map(|o| o.path)
                            .collect(),
                        cx,
                    );
                }
            }
        }
    }

    /// Takes removed items out of every list.
    fn forget(&mut self, gone: Vec<PathBuf>, cx: &mut Context<Self>) {
        let is_gone = |p: &Path| gone.iter().any(|g| p.starts_with(g));
        if let Some(s) = &self.scan {
            let mut t = s.tree();
            let root = t.root.clone();
            for g in &gone {
                t.remove(g);
            }
            // The folder on screen may itself be gone.
            while self.at != 0 && is_gone(&t.path(self.at)) {
                self.at = t.nodes[self.at as usize].parent;
            }
            drop(t);
            if let Ok(v) = system::volume(&root)
                && let Some(old) = &mut self.scanned
            {
                (old.free, old.total) = (v.free, v.total);
            }
        }
        self.volumes = system::volumes();
        self.picked.retain(|p, _| !is_gone(p));
        if let Load::Ready(j) = &mut self.junk {
            j.iter_mut()
                .for_each(|f| f.hits.retain(|h| !is_gone(&h.path)));
            j.retain(|f| !f.hits.is_empty());
        }
        if let Load::Ready(d) = &mut self.dupes {
            d.iter_mut().for_each(|g| g.files.retain(|f| !is_gone(f)));
            d.retain(|g| g.files.len() > 1);
        }
        if let Load::Ready(p) = &mut self.parts {
            p.retain(|p| !is_gone(&p.0.path));
        }
        // On macOS the app itself was among the removed items; elsewhere `remove_app` notices.
        if MAC
            && let Load::Ready(a) = &self.apps
            && let Some(app) = a.iter().find(|a| is_gone(&a.path)).cloned()
        {
            self.show_leftovers(app, cx);
        }
        self.read_history();
        self.refresh_large();
        self.relayout();
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.review.as_ref().and_then(|r| r.plan.get()) else {
            return;
        };
        let json = serde_json::to_vec_pretty(plan).unwrap();
        let ask = cx.prompt_for_new_path(&self.home.join("Documents"), Some("alpona-dry-run.json"));
        cx.spawn(async move |ui, cx| {
            if let Ok(Ok(Some(p))) = ask.await {
                let r = std::fs::write(&p, json);
                ui.update(cx, |ui, cx| {
                    ui.note = Some(match r {
                        Ok(()) => format!("Saved to {}", p.display()),
                        Err(e) => format!("Not saved: {e}"),
                    });
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn read_history(&mut self) {
        self.history = history(&self.data.join("history.jsonl"));
        self.see_returns();
    }

    fn see_returns(&mut self) {
        self.can_return = self
            .history
            .iter()
            .take(pages::PAST)
            .map(|r| {
                let o = &r.outcome;
                o.status == Status::Done && o.trashed_to.is_some() && !o.path.exists()
            })
            .collect();
    }

    fn put_back(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.dry {
            self.note =
                Some("Dry run is on, so nothing was moved. Turn it off to restore items.".into());
            return cx.notify();
        }
        let o = self.history[i].outcome.clone();
        self.note = Some(match restore(&o) {
            Ok(()) => format!("Restored {}", o.path.display()),
            Err(e) => format!("Not restored: {e}. You can still find it in the {TRASH}."),
        });
        self.see_returns();
        cx.notify();
    }

    /// Keeps a choice that is on unless its `<name>-off` marker exists.
    fn remember(&mut self, name: &str, on: bool) {
        let flag = self.data.join(format!("{name}-off"));
        let saved = if on {
            // Emptying the marker is not enough, and only `core::clean` removes files: rename it away.
            if flag.exists() {
                std::fs::rename(&flag, self.data.join(format!("{name}-on")))
            } else {
                Ok(())
            }
        } else {
            std::fs::create_dir_all(&self.data).and_then(|()| std::fs::write(&flag, b""))
        };
        if let Err(e) = saved {
            self.note = Some(format!("This choice lasts until you quit: {e}"));
        }
    }

    // ------------------------------------------------------------ updates

    fn set_look(&mut self, on: bool, cx: &mut Context<Self>) {
        self.remember("update-check", on);
        self.look = on;
        cx.notify();
    }

    /// `asked`: someone pressed the button, so say what came of it even if that is nothing.
    fn look_for_update(&mut self, asked: bool, cx: &mut Context<Self>) {
        if self.kind == update::Kind::Store
            || !matches!(self.news, News::None | News::Newest | News::Failed(_))
        {
            return;
        }
        if asked {
            self.news = News::Looking;
        }
        let kind = self.kind.clone();
        self.later(
            cx,
            move || update::check(&kind),
            move |ui, got, _| {
                ui.news = match got {
                    Ok(Some(new)) => News::Found(new),
                    Ok(None) if asked => News::Newest,
                    Err(why) if asked => News::Failed(why),
                    _ => return,
                }
            },
        );
        cx.notify();
    }

    fn update_now(&mut self, cx: &mut Context<Self>) {
        let News::Found(new) = self.news.clone() else {
            return;
        };
        if new.file.is_none() {
            return cx.open_url(update::PAGE);
        }
        self.news = News::Working(new.clone());
        let (kind, folder) = (self.kind.clone(), update::folder(&self.data));
        let version = new.version.clone();
        self.later(
            cx,
            move || {
                let file = update::download(&new, &folder)?;
                // The Windows installer replaces files in use only after a restart, so it waits for that.
                if cfg!(windows) {
                    return Ok(Some(file));
                }
                update::install(&kind, &file, &new.version).map(|()| None)
            },
            move |ui, done: Result<_, String>, _| {
                ui.news = match done {
                    Ok(file) => {
                        ui.setup = file;
                        News::Ready(version)
                    }
                    Err(why) => News::Failed(why),
                }
            },
        );
        cx.notify();
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        if self.review.as_ref().is_some_and(|r| r.running)
            || matches!(self.task, Some((_, Load::Busy)))
        {
            self.note = Some("Alpona is still working. Restart when it has finished.".into());
            return cx.notify();
        }
        if let Some(file) = &self.setup
            && let Err(why) = update::install(&self.kind, file, "")
        {
            self.news = News::Failed(why);
            return cx.notify();
        }
        update::reopen_after_quit(&self.kind);
        cx.quit();
    }

    fn set_dry(&mut self, on: bool, cx: &mut Context<Self>) {
        self.remember("dry-run", on);
        self.dry = on;
        if let Some(r) = self.review.as_mut().filter(|r| !r.running) {
            r.outcomes = None;
        }
        cx.notify();
    }

    // ------------------------------------------------------------ pages' data

    fn enter(&mut self, page: Page) {
        if page != self.page {
            (self.from, self.page, self.entered) = (self.page, page, Instant::now());
        }
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.enter(page);
        match page {
            Page::Apps if matches!(self.apps, Load::None) => self.load_apps(cx),
            Page::Startup => self.load_startup(cx),
            Page::History => self.read_history(),
            _ => {}
        }
        cx.notify();
    }

    fn smart_scan(&mut self, cx: &mut Context<Self>) {
        self.enter(Page::Smart);
        self.junk = Load::Busy;
        let home = self.home.clone();
        self.later(
            cx,
            move || rules::find(rules::builtin(), &home, &system::Running::now()),
            |ui, found, cx| {
                let safe: Vec<_> = found
                    .iter()
                    .filter(|f| f.rule.level == Level::Safe)
                    .flat_map(rule_picks)
                    .collect();
                ui.junk = Load::Ready(found);
                ui.set_all(safe, true, cx);
                if let Some(s) = ui.scan.clone().filter(|s| s.done.load(Relaxed)) {
                    ui.find_projects(s, cx);
                }
            },
        );
        if self.scan.is_none()
            && let Some(v) = self.volumes.first().cloned()
        {
            self.scan_volume(v, cx);
        }
        cx.notify();
    }

    fn find_projects(&mut self, scan: Arc<Scan>, cx: &mut Context<Self>) {
        let home = self.home.clone();
        self.later(
            cx,
            move || rules::projects(&scan, &home),
            |ui, found, _| {
                if let Load::Ready(j) = &mut ui.junk {
                    j.retain(|f| f.rule.id != "projects");
                    j.extend(found);
                }
            },
        );
    }

    fn refresh_large(&mut self) {
        let Some(s) = self.scan.as_ref().filter(|s| s.done.load(Relaxed)) else {
            return;
        };
        let t = s.tree();
        let before = alpona_core::now() - self.min_days * 86400;
        let mut v: Vec<Big> = (0..t.nodes.len() as u32)
            .filter_map(|i| {
                let n = &t.nodes[i as usize];
                let used = n.mtime.max(n.atime);
                (n.kind == Kind::File
                    && n.size >= self.min_size
                    && (self.min_days == 0 || used < before))
                    .then(|| Big {
                        path: t.path(i),
                        size: n.size,
                        used,
                    })
            })
            .filter(|b| protected(&b.path, &self.home).is_none() && !in_app(&b.path))
            .collect();
        drop(t);
        v.sort_by_key(|b| std::cmp::Reverse(b.size));
        self.large = v;
    }

    fn find_dupes(&mut self, cx: &mut Context<Self>) {
        let Some(scan) = self.scan.clone().filter(|s| s.done.load(Relaxed)) else {
            return;
        };
        self.dupes = Load::Busy;
        (self.dupes_stop, self.dupes_read) = (Arc::default(), Arc::default());
        let (home, stop, read) = (
            self.home.clone(),
            self.dupes_stop.clone(),
            self.dupes_read.clone(),
        );
        self.later(
            cx,
            move || {
                let files = dupes::candidates(&scan.tree(), &home);
                dupes::find(files, &stop, &read)
            },
            |ui, g, _| ui.dupes = Load::Ready(g),
        );
        self.tick(cx);
        cx.notify();
    }

    fn load_apps(&mut self, cx: &mut Context<Self>) {
        self.apps = Load::Busy;
        let home = self.home.clone();
        self.later(
            cx,
            move || {
                let all = apps::installed(&home);
                let icons = all
                    .iter()
                    .map(|a| {
                        let data = apps::icon(a)?;
                        let kind = if data.starts_with(b"\x89PNG") {
                            ImageFormat::Png
                        } else if data.starts_with(b"BM") {
                            ImageFormat::Bmp
                        } else {
                            ImageFormat::Svg
                        };
                        Some(Arc::new(Image::from_bytes(kind, data)))
                    })
                    .collect();
                (all, icons)
            },
            |ui, (all, icons), _| (ui.apps, ui.icons) = (Load::Ready(all), icons),
        );
    }

    /// Shows one app's files, or with `None` the leftovers of apps that are gone.
    fn open_app(&mut self, i: Option<usize>, cx: &mut Context<Self>) {
        let Load::Ready(all) = &self.apps else { return };
        let (all, home) = (all.clone(), self.home.clone());
        (self.app, self.gone, self.parts) = (i, None, Load::Busy);
        self.later(
            cx,
            move || {
                let busy = MAC && i.is_some_and(|i| system::Running::now().has(&all[i].id));
                let picks = match i {
                    Some(i) => apps::uninstall(&all[i], &all, &home),
                    None => apps::orphans(&all, &home),
                };
                let mut v: Vec<(Pick, u64)> = picks
                    .into_iter()
                    .map(|p| (measure(&p.path).map_or(0, |m| m.size), p))
                    .map(|(s, p)| (p, s))
                    .collect();
                let first = usize::from(MAC && i.is_some()); // the app itself stays on top
                v[first..].sort_by_key(|p| std::cmp::Reverse(p.1));
                (v, busy)
            },
            move |ui, (v, busy), _| {
                if ui.app == i && ui.gone.is_none() {
                    ui.app_busy = busy;
                    ui.parts = Load::Ready(v);
                }
            },
        );
        cx.notify();
    }

    /// After an app is gone: looks again for everything that belonged to it.
    fn show_leftovers(&mut self, app: Installed, cx: &mut Context<Self>) {
        let home = self.home.clone();
        (self.app, self.app_busy, self.parts) = (None, false, Load::Busy);
        self.gone = Some(app.clone());
        self.load_apps(cx);
        let id = app.id.clone();
        self.later(
            cx,
            move || {
                let all = apps::installed(&home);
                let mut v: Vec<(Pick, u64)> = apps::leftovers(&app, &all, &home, true)
                    .into_iter()
                    .filter(|p| p.path.symlink_metadata().is_ok())
                    .map(|p| (measure(&p.path).map_or(0, |m| m.size), p))
                    .map(|(s, p)| (p, s))
                    .collect();
                v.sort_by_key(|p| std::cmp::Reverse(p.1));
                v
            },
            move |ui, v, _| {
                if ui.gone.as_ref().is_some_and(|g| g.id == id) {
                    ui.parts = Load::Ready(v);
                }
            },
        );
        cx.notify();
    }

    /// Linux and Windows: the system's own uninstaller, after showing what it would take.
    fn remove_app(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = self.apps.get().and_then(|a| a.get(i)).cloned() else {
            return;
        };
        let Some(r) = app.remover.clone() else { return };
        let look = {
            let r = r.clone();
            cx.background_spawn(async move { apps::preview(&r) })
        };
        let dry = self.dry;
        self.task = Some((REMOVE, Load::Busy));
        cx.notify();
        cx.spawn_in(window, async move |ui, cx| {
            let text: String = look.await.chars().take(900).collect();
            let sure = !dry && {
                let answer = ui.update_in(cx, |_, window, cx| {
                    window.prompt(
                        PromptLevel::Warning,
                        &format!("Uninstall {}?", app.name),
                        Some(if text.is_empty() {
                            "Its own uninstaller does the work. Afterwards you see what it left behind."
                        } else {
                            &text
                        }),
                        &["Uninstall", "Cancel"],
                        cx,
                    )
                });
                match answer {
                    Ok(a) => a.await == Ok(0),
                    Err(_) => false,
                }
            };
            if !sure {
                let said = dry.then(|| {
                    let line = format!("Dry run. Would run: {}", r.run.join(" "));
                    Load::Ready(Ok([line, text].join("\n").trim().to_owned()))
                });
                return ui.update(cx, |ui, cx| {
                    ui.task = said.map(|s| (REMOVE, s));
                    cx.notify();
                });
            }
            let (home, id, version) = (ui.read_with(cx, |ui, _| ui.home.clone())?, app.id.clone(), app.version.clone());
            let (result, still) = cx
                .background_spawn(async move {
                    let result = apps::run_remover(&r.run);
                    let still = apps::installed(&home).iter().any(|a| a.id == id && a.version == version);
                    (result, still)
                })
                .await;
            ui.update(cx, |ui, cx| {
                match (result, still) {
                    (_, false) => {
                        ui.task = None;
                        ui.show_leftovers(app, cx);
                    }
                    (Err(e), _) => ui.task = Some((REMOVE, Load::Ready(Err(e)))),
                    // Many Windows uninstallers go on in a second program.
                    (Ok(_), true) => {
                        let e = "It is still installed. If its uninstaller is open, finish there, then press Uninstall again.";
                        ui.task = Some((REMOVE, Load::Ready(Err(e.into()))));
                    }
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn load_startup(&mut self, cx: &mut Context<Self>) {
        let home = self.home.clone();
        self.later(
            cx,
            move || apps::startup(&home),
            |ui, s, _| ui.startup = Load::Ready(s),
        );
    }

    fn switch_startup(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(s) = self.startup.get().and_then(|v| v.get(i)).cloned() else {
            return;
        };
        if self.dry {
            self.note = Some(format!(
                "Dry run is on. Would turn {} {}.",
                if s.enabled { "off" } else { "on" },
                s.name()
            ));
        } else if let Err(e) = apps::set_startup(&s, !s.enabled) {
            self.note = Some(e);
        }
        self.load_startup(cx);
        cx.notify();
    }

    fn run_task(&mut self, t: system::Task, cx: &mut Context<Self>) {
        if self.dry {
            self.task = Some((
                t.name,
                Load::Ready(Ok(format!("Dry run. Would run: {}", t.command))),
            ));
            return cx.notify();
        }
        let dir = self.data.clone();
        self.work(t.name, move || system::run_task(&t, &dir), cx);
    }

    /// Reads purgeable space, snapshots and system volumes. Changes nothing.
    fn look_at_space(&mut self, cx: &mut Context<Self>) {
        if cfg!(target_os = "macos") && !matches!(self.space, Load::Busy) {
            self.space = Load::Busy;
            self.later(cx, space::look, |ui, s, _| ui.space = Load::Ready(s));
            cx.notify();
        }
    }

    fn free_purgeable(&mut self, bytes: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.dry {
            let text = format!("Dry run. Would ask macOS to free up to {}.", human(bytes));
            self.task = Some((PURGE, Load::Ready(Ok(text))));
            return cx.notify();
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Free up to {}?", human(bytes)),
            Some("macOS chooses what goes: caches, old snapshots and files it can download again. They do not go to the Trash."),
            &["Free space", "Cancel"],
            cx,
        );
        cx.spawn(async move |ui, cx| {
            if answer.await == Ok(0) {
                ui.update(cx, |ui, cx| ui.work(PURGE, move || space::purge(bytes), cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Snapshots cannot be brought back, so this asks first.
    fn remove_snapshots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let task = space::snapshot_task();
        if self.dry {
            return self.run_task(task, cx);
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Remove local Time Machine snapshots?",
            Some("You can no longer restore files from them. Backups on your backup disk stay."),
            &["Remove", "Cancel"],
            cx,
        );
        cx.spawn(async move |ui, cx| {
            if answer.await == Ok(0) {
                ui.update(cx, |ui, cx| ui.run_task(task, cx)).ok();
            }
        })
        .detach();
    }

    /// Runs one maintenance job and shows its result next to it.
    fn work(
        &mut self,
        name: &'static str,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.task = Some((name, Load::Busy));
        self.later(cx, job, move |ui, r, cx| {
            ui.task = Some((name, Load::Ready(r)));
            ui.volumes = system::volumes();
            if ui.space.get().is_some() {
                ui.look_at_space(cx);
            }
        });
        cx.notify();
    }

    /// Measures locked folders with administrator rights. Reads only, so it is allowed in a dry run.
    fn measure_locked(&mut self, cx: &mut Context<Self>) {
        let Some(scan) = self.scan.clone().filter(|s| s.done.load(Relaxed)) else {
            return;
        };
        let dir = self.data.clone();
        self.later(
            cx,
            move || {
                let paths: Vec<PathBuf> = scan
                    .unreadable
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|u| u.0.clone())
                    .collect();
                let text = system::as_admin("measure", &serde_json::to_vec(&paths).unwrap(), &dir)?;
                let got: Vec<(PathBuf, u64, u64)> =
                    serde_json::from_str(&text).map_err(|e| e.to_string())?;
                let mut t = scan.tree();
                let mut sum = 0;
                for (p, size, files) in &got {
                    if let Some(id) = t.find(p) {
                        t.add(id, *size, *files);
                        sum += size;
                    }
                }
                drop(t);
                scan.unreadable
                    .lock()
                    .unwrap()
                    .retain(|u| !got.iter().any(|g| g.0 == u.0));
                Ok::<u64, String>(sum)
            },
            |ui, r, _| {
                ui.note = Some(match r {
                    Ok(n) => format!("Locked folders hold {}.", human(n)),
                    Err(e) => format!("Not measured: {e}"),
                });
                ui.relayout();
            },
        );
    }

    // ------------------------------------------------------------ keys

    /// Tab and Shift-Tab. An open review sheet keeps the focus to itself.
    fn step(&self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        for _ in 0..5000 {
            if back {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            let inside = !self.sheet_focus.is_focused(window)
                && self.sheet_focus.contains_focused(window, cx);
            if self.review.is_none() || inside {
                break;
            }
        }
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if let Some((_, id, at)) = self.menu {
            let n = self.menu_items(id).len();
            match k.key.as_str() {
                "down" => self.menu.as_mut().unwrap().2 = (at + 1) % n,
                "up" => self.menu.as_mut().unwrap().2 = (at + n - 1) % n,
                "enter" | "space" => self.menu_pick(at, window, cx),
                _ => self.menu = None,
            }
            cx.stop_propagation();
            return cx.notify();
        }
        if k.modifiers.secondary(cx) {
            if self.review.is_some() {
                return;
            }
            match k.key.as_str() {
                "r" => self.start_review(cx),
                "f" => {
                    self.show(Page::Map, cx);
                    window.focus(&self.search_focus, cx);
                }
                n => {
                    if let Some(p) = n
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| PAGES.get(n.wrapping_sub(1)))
                    {
                        self.show(p.0, cx);
                    }
                }
            }
            return cx.notify();
        }
        if k.key == "escape" {
            if self.review.is_some() {
                return self.close_review(window, cx);
            }
            self.query.clear();
            self.note = None;
            self.relayout();
            window.focus(&self.focus, cx);
            return cx.notify();
        }
        if self.search_focus.is_focused(window) {
            let used = match k.key.as_str() {
                "enter" | "down" => {
                    window.focus(&self.focus, cx);
                    true
                }
                _ => self.search_key(k, cx),
            };
            if used {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        // Buttons handle their own Enter and Space.
        if self.page != Page::Map || self.review.is_some() || !self.focus.is_focused(window) {
            return;
        }
        let row = self.rows.get(self.cursor).copied();
        match (k.key.as_str(), row) {
            ("down", _) => self.cursor = (self.cursor + 1).min(self.rows.len().saturating_sub(1)),
            ("up", _) => self.cursor = self.cursor.saturating_sub(1),
            ("enter" | "right", Some(id)) => return self.go(id, cx),
            ("backspace" | "left", _) => return self.up(cx),
            ("space", Some(id)) => return self.toggle_node(id, cx),
            _ => return,
        }
        self.hover = self.rows.get(self.cursor).map(|&r| map::What::Node(r));
        self.list
            .scroll_to_item(self.cursor, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// What can be done with one item of the map.
    fn menu_items(&self, id: u32) -> Vec<(&'static str, Act)> {
        let Some(scan) = &self.scan else {
            return vec![];
        };
        let (dir, path) = {
            let t = scan.tree();
            (t.nodes[id as usize].kind == Kind::Dir, t.path(id))
        };
        let mut v = Vec::new();
        if dir {
            v.push(("Open", Act::Open));
        }
        v.push(if self.picked.contains_key(&path) {
            ("Untick", Act::Tick)
        } else {
            ("Tick to remove", Act::Tick)
        });
        if MAC {
            v.push(("Quick Look", Act::Look));
        }
        v.push((
            if MAC {
                "Show in Finder"
            } else if WINDOWS {
                "Show in File Explorer"
            } else {
                "Show in file manager"
            },
            Act::Show,
        ));
        v.push(("Copy path", Act::Copy));
        v
    }

    fn open_menu(&mut self, at: Point<Pixels>, id: u32, cx: &mut Context<Self>) {
        self.menu = Some((at, id, 0));
        cx.notify();
    }

    fn menu_pick(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, id, _)) = self.menu.take() else {
            return;
        };
        let act = self.menu_items(id).get(i).map(|x| x.1);
        let (Some(act), Some((path, _))) = (act, self.node_path(id)) else {
            return;
        };
        match act {
            Act::Open => self.go(id, cx),
            Act::Tick => self.toggle_node(id, cx),
            Act::Look => window.preview_file(&path, &Look),
            Act::Show => cx.reveal_path(&path),
            Act::Copy => {
                cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()))
            }
        }
        cx.notify();
    }

    fn look(&mut self, window: &mut Window) {
        if let Some((p, _)) = self.rows.get(self.cursor).and_then(|&r| self.node_path(r)) {
            window.preview_file(&p, &Look);
        }
    }
}

pub fn rule_picks(f: &Found) -> Vec<(Pick, u64)> {
    f.picks()
        .into_iter()
        .zip(&f.hits)
        .map(|(p, h)| (p, h.measure.size))
        .collect()
}
