//! Drives the real window code against a temp home folder.
use super::*;
use core::prelude::v1::test;
use std::fs;

/// A rule of this system and a file it finds.
const CACHE: (&str, &str) = if MAC {
    ("app-cache", "Library/Caches/org.example.x/blob")
} else if WINDOWS {
    ("python-cache", "AppData/Local/pip/cache/blob")
} else {
    ("app-cache", ".cache/org.example.x/blob")
};

struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Self {
        let tmp = alpona_core::true_path(std::env::temp_dir());
        let p = tmp.join(format!("alpona-ui-{name}-{}", std::process::id()));
        for (f, mb) in [
            ("Movies/a.mov", 6),
            ("Movies/b.mov", 3),
            ("work/deep/er/c.bin", 4),
            ("work/copy.bin", 0),
            (CACHE.1, 2),
        ] {
            let f = p.join(f);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            if mb > 0 {
                fs::write(f, vec![mb as u8; mb << 20]).unwrap();
            }
        }
        fs::write(
            p.join("work/copy.bin"),
            fs::read(p.join("work/deep/er/c.bin")).unwrap(),
        )
        .unwrap();
        Self(p)
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn window<'a>(h: &Home, cx: &'a mut TestAppContext) -> (Entity<Ui>, &'a mut VisualTestContext) {
    let (home, data) = (h.0.clone(), h.0.join("data"));
    let (ui, cx) = cx.add_window_view(|w, cx| {
        cx.bind_keys(keys());
        Ui::new(home, data, w, cx)
    });
    let v = Volume {
        path: h.0.clone(),
        name: "Test".into(),
        total: 0,
        free: 0,
    };
    ui.update(cx, |ui, cx| ui.scan_volume(v, cx));
    let scan = ui.read_with(cx, |ui, _| ui.scan.clone().unwrap());
    while !scan.done.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(5));
    }
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    (ui, cx)
}

fn names(ui: &Entity<Ui>, cx: &VisualTestContext) -> Vec<String> {
    ui.read_with(cx, |ui, _| {
        let t = ui.scan.as_ref().unwrap().tree();
        ui.rows
            .iter()
            .map(|&r| t.nodes[r as usize].name.to_string_lossy().into_owned())
            .collect()
    })
}

#[gpui::test]
fn keyboard_flow_from_map_to_real_removal(cx: &mut TestAppContext) {
    let h = Home::new("flow");
    let (ui, cx) = window(&h, cx);
    let third = CACHE.1.split('/').next().unwrap();
    assert_eq!(names(&ui, cx), ["Movies", "work", third]);
    assert!(
        ui.read_with(cx, |ui, _| ui.dry),
        "the first launch must be a dry run"
    );

    cx.simulate_keystrokes("enter"); // into Movies
    assert_eq!(names(&ui, cx), ["a.mov", "b.mov"]);
    cx.simulate_keystrokes("down space secondary-r"); // choose b.mov, review
    cx.run_until_parked();
    let b = h.0.join("Movies/b.mov");
    ui.read_with(cx, |ui, _| {
        let p = ui.review.as_ref().unwrap().plan.get().unwrap();
        assert_eq!(p.items.len(), 1);
        assert_eq!(p.items[0].path, b);
    });

    // Dry run on: the button runs every check and removes nothing.
    ui.update(cx, |ui, cx| {
        ui.review.as_mut().unwrap().plan = Load::Ready({
            let _ = cx;
            let mut p = ui.review.as_ref().unwrap().plan.get().unwrap().clone();
            p.set_action(Action::Delete);
            p
        })
    });
    cx.update(|w, cx| ui.update(cx, |ui, cx| ui.confirm(w, cx)));
    cx.run_until_parked();
    assert_eq!(
        ui.read_with(cx, |ui, _| ui
            .review
            .as_ref()
            .unwrap()
            .outcomes
            .as_ref()
            .unwrap()[0]
            .status),
        Status::WouldDo
    );
    assert!(b.exists() && !h.0.join("data/history.jsonl").exists());

    // Dry run off: permanent removal asks, and Cancel means nothing happens.
    ui.update(cx, |ui, cx| ui.set_dry(false, cx));
    cx.update(|w, cx| ui.update(cx, |ui, cx| ui.confirm(w, cx)));
    cx.run_until_parked();
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert!(b.exists());
    cx.update(|w, cx| ui.update(cx, |ui, cx| ui.confirm(w, cx)));
    cx.run_until_parked();
    cx.simulate_prompt_answer("Delete");
    cx.run_until_parked();
    assert!(!b.exists());
    ui.read_with(cx, |ui, _| {
        assert_eq!(
            ui.review.as_ref().unwrap().outcomes.as_ref().unwrap()[0].status,
            Status::Done
        );
        assert!(ui.picked.is_empty() && ui.history.len() == 1);
    });
    assert_eq!(names(&ui, cx), ["a.mov"]);
    // Keys still work when the button that had the focus is gone.
    cx.update(|w, cx| {
        let gone = cx.focus_handle();
        w.focus(&gone, cx);
    });
    cx.run_until_parked();
    // Close, go up, and the choice survives a restart.
    cx.simulate_keystrokes("escape backspace");
    assert!(ui.read_with(cx, |ui, _| ui.review.is_none() && ui.at == 0));
    assert!(h.0.join("data/dry-run-off").exists());
}

#[gpui::test]
fn main_folders_cannot_be_chosen(cx: &mut TestAppContext) {
    let h = Home::new("main");
    let (ui, cx) = window(&h, cx);
    cx.simulate_keystrokes("space"); // Movies itself
    ui.read_with(cx, |ui, _| {
        assert!(ui.picked.is_empty() && ui.note.is_some())
    });
}

#[gpui::test]
fn search_and_mouse(cx: &mut TestAppContext) {
    let h = Home::new("search");
    let (ui, cx) = window(&h, cx);
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("C.B");
    assert_eq!(names(&ui, cx), ["c.bin"]);
    cx.simulate_keystrokes("escape");
    assert_eq!(names(&ui, cx).len(), 3);
    // Click the first ring just right of twelve o'clock: the largest folder.
    let b = ui.read_with(cx, |ui, _| ui.map_bounds.get());
    let r = map::radius(b);
    let p = point(b.center().x + px(r * 0.05), b.center().y - px(r * 0.36));
    cx.simulate_click(p, Modifiers::default());
    assert_eq!(names(&ui, cx), ["a.mov", "b.mov"]);
    cx.simulate_click(b.center(), Modifiers::default());
    assert_eq!(ui.read_with(cx, |ui, _| ui.at), 0);
}

#[gpui::test]
fn duplicates_never_lose_the_last_copy(cx: &mut TestAppContext) {
    let h = Home::new("dupes");
    let (ui, cx) = window(&h, cx);
    ui.update(cx, |ui, cx| {
        ui.show(Page::Dupes, cx);
        ui.find_dupes(cx);
    });
    cx.executor().allow_parking();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    let files = ui.read_with(cx, |ui, _| {
        let g = ui.dupes.get().unwrap();
        assert_eq!((g.len(), g[0].files.len()), (1, 2));
        g[0].files.clone()
    });
    for all in [false, true] {
        ui.update(cx, |ui, cx| {
            ui.review = None;
            ui.set_all(
                files[usize::from(!all)..]
                    .iter()
                    .map(|f| (Pick::chosen(f), 1))
                    .collect(),
                true,
                cx,
            );
            ui.start_review(cx);
        });
        cx.run_until_parked();
        ui.read_with(cx, |ui, _| {
            let p = ui.review.as_ref().unwrap().plan.get().unwrap();
            assert_eq!(p.items.len(), if all { 0 } else { 1 });
        });
    }
}

#[gpui::test]
fn every_page_draws(cx: &mut TestAppContext) {
    let h = Home::new("pages");
    let (ui, cx) = window(&h, cx);
    ui.update(cx, |ui, cx| ui.smart_scan(cx));
    for (page, _) in PAGES {
        ui.update(cx, |ui, cx| ui.show(page, cx));
        cx.run_until_parked();
    }
    ui.read_with(cx, |ui, _| {
        let ids: Vec<_> = ui
            .junk
            .get()
            .unwrap()
            .iter()
            .map(|f| f.rule.id.as_str())
            .collect();
        assert!(ids.contains(&CACHE.0), "{ids:?}")
    });
}

#[gpui::test]
fn an_update_waits_for_the_user(cx: &mut TestAppContext) {
    let h = Home::new("news");
    let (ui, cx) = window(&h, cx);
    ui.update(cx, |ui, cx| {
        assert!(
            ui.look && ui.news == News::None,
            "a window must not go online by itself"
        );
        ui.news = News::Found(Update {
            version: "9.0.0".into(),
            file: None,
        });
        ui.show(Page::Care, cx);
        ui.set_look(false, cx);
    });
    cx.run_until_parked();
    assert!(h.0.join("data/update-check-off").exists());
    ui.update(cx, |ui, cx| {
        ui.set_look(true, cx);
        // A copy that cannot replace itself is never touched: the button opens the download page.
        ui.update_now(cx);
        assert!(matches!(ui.news, News::Found(_)));
        // Nor is it closed in the middle of a task.
        (ui.news, ui.task) = (News::Ready("9.0.0".into()), Some((PURGE, Load::Busy)));
        ui.restart(cx);
        assert!(ui.note.take().is_some());
        ui.show(Page::Map, cx);
    });
    cx.run_until_parked();
    assert!(!h.0.join("data/update-check-off").exists());
}

#[gpui::test]
fn dry_run_frees_no_purgeable_space(cx: &mut TestAppContext) {
    let h = Home::new("purge");
    let (ui, cx) = window(&h, cx);
    ui.update_in(cx, |ui, window, cx| {
        assert!(ui.dry);
        ui.free_purgeable(5_000_000_000, window, cx);
        assert!(matches!(&ui.task, Some((PURGE, Load::Ready(Ok(t)))) if t.starts_with("Dry run")));
        // With dry run off, nothing starts before the question is answered.
        (ui.dry, ui.task) = (false, None);
        ui.free_purgeable(5_000_000_000, window, cx);
    });
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    ui.read_with(cx, |ui, _| assert!(ui.task.is_none()));
}

/// After an app is gone its data is listed, can be ticked at once and ends in the normal review.
#[cfg(target_os = "macos")]
#[gpui::test]
fn leftovers_show_after_an_uninstall(cx: &mut TestAppContext) {
    let h = Home::new("gone");
    let (ui, cx) = window(&h, cx);
    let app = Installed {
        path: h.0.join("Applications/X.app"),
        name: "Example X".into(),
        id: "org.example.x".into(),
        version: "1".into(),
        size: 0,
        remover: None,
    };
    fs::create_dir_all(&app.path).unwrap();
    ui.update(cx, |ui, cx| {
        ui.show(Page::Apps, cx);
        ui.apps = Load::Ready(vec![app.clone()]);
        ui.forget(vec![app.path.clone()], cx);
    });
    cx.run_until_parked();
    let cache = h.0.join("Library/Caches/org.example.x");
    ui.update(cx, |ui, cx| {
        assert!(ui.gone.is_some());
        let v = ui.parts.get().unwrap().clone();
        assert!(v.iter().any(|p| p.0.path == cache), "{v:?}");
        ui.set_all(v, true, cx);
        ui.start_review(cx);
    });
    cx.run_until_parked();
    ui.read_with(cx, |ui, _| {
        let plan = ui.review.as_ref().unwrap().plan.get().unwrap();
        assert!(plan.items.iter().any(|i| i.path == cache), "{plan:?}");
    });
}

/// Tab must not reach the buttons behind the sheet, and messages must show on it.
#[gpui::test]
fn the_review_sheet_keeps_the_focus(cx: &mut TestAppContext) {
    let h = Home::new("focus");
    let (ui, cx) = window(&h, cx);
    cx.simulate_keystrokes("enter down space secondary-r");
    cx.run_until_parked();
    let inside = |cx: &mut VisualTestContext| {
        cx.update(|w, cx| ui.read(cx).sheet_focus.contains_focused(w, cx))
    };
    assert!(inside(cx));
    for key in ["tab", "tab", "tab", "tab", "tab", "tab", "shift-tab"] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert!(inside(cx), "{key} left the sheet");
    }
    cx.simulate_keystrokes("secondary-2");
    assert!(ui.read_with(cx, |ui, _| ui.page == Page::Map));
    cx.simulate_keystrokes("escape");
    assert!(ui.read_with(cx, |ui, _| ui.review.is_none()));
}

/// What a stopped scan did not reach is not "hidden space".
#[gpui::test]
fn a_stopped_scan_claims_no_hidden_space(cx: &mut TestAppContext) {
    let h = Home::new("stopped");
    let (ui, cx) = window(&h, cx);
    ui.update(cx, |ui, _| {
        let v = ui.scanned.as_mut().unwrap();
        (v.total, v.free) = (1 << 40, 0);
        let scan = ui.scan.clone().unwrap();
        assert!(ui.hidden(&scan.tree()) > 0);
        ui.stop_scan();
        assert_eq!(ui.hidden(&scan.tree()), 0);
    });
}

#[gpui::test]
fn snapshots_go_only_after_a_yes(cx: &mut TestAppContext) {
    let h = Home::new("snapshots");
    let (ui, cx) = window(&h, cx);
    ui.update_in(cx, |ui, window, cx| {
        ui.dry = false;
        ui.remove_snapshots(window, cx);
        assert!(ui.task.is_none());
    });
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    ui.read_with(cx, |ui, _| assert!(ui.task.is_none()));
}

#[gpui::test]
fn search_edits_like_a_text_field(cx: &mut TestAppContext) {
    let h = Home::new("edit");
    let (ui, cx) = window(&h, cx);
    let text = |cx: &VisualTestContext| ui.read_with(cx, |ui, _| ui.query.clone());
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    cx.write_to_clipboard(ClipboardItem::new_string("আলপনা\nb".into()));
    cx.simulate_keystrokes("secondary-v");
    assert_eq!(text(cx), "আলপনা b");
    cx.simulate_keystrokes("left backspace backspace home delete");
    assert_eq!(text(cx), "লপনb");
    cx.simulate_keystrokes("shift-right secondary-x end secondary-v");
    assert_eq!(text(cx), "পনbল");
    cx.simulate_keystrokes("secondary-a backspace");
    assert_eq!(text(cx), "");
    // An input method composes "ni", then replaces it.
    cx.update(|w, cx| {
        ui.update(cx, |ui, cx| {
            ui.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, cx);
            assert_eq!(ui.marked_text_range(w, cx), Some(0..2));
            ui.replace_text_in_range(None, "你😀", w, cx);
            assert_eq!(ui.selected_text_range(false, w, cx).unwrap().range, 3..3);
        })
    });
    assert_eq!(text(cx), "你😀");
}

#[gpui::test]
fn the_item_menu_ticks_only_when_asked(cx: &mut TestAppContext) {
    let h = Home::new("menu");
    let (ui, cx) = window(&h, cx);
    cx.simulate_keystrokes("enter shift-f10"); // a.mov
    cx.run_until_parked();
    ui.read_with(cx, |ui, _| {
        assert!(ui.menu.is_some() && ui.picked.is_empty())
    });
    cx.simulate_keystrokes("escape");
    ui.read_with(cx, |ui, _| {
        assert!(ui.menu.is_none() && ui.picked.is_empty())
    });
    let b = ui.read_with(cx, |ui, _| ui.map_bounds.get());
    let p = point(
        b.center().x + px(map::radius(b) * 0.05),
        b.center().y - px(map::radius(b) * 0.36),
    );
    cx.simulate_mouse_down(p, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(p, MouseButton::Right, Modifiers::default());
    ui.read_with(cx, |ui, _| {
        assert!(ui.menu.is_some() && ui.picked.is_empty())
    });
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("shift-f10 enter");
    ui.read_with(cx, |ui, _| {
        assert!(ui.menu.is_none());
        assert!(ui.picked.contains_key(&h.0.join("Movies/a.mov")));
    });
}

#[gpui::test]
fn text_size_is_kept_and_fits_the_window(cx: &mut TestAppContext) {
    let h = Home::new("size");
    let (ui, cx) = window(&h, cx);
    ui.update(cx, |ui, _| ui.zoom_wish = 1.);
    cx.simulate_resize(size(px(1880.), px(1240.)));
    cx.simulate_keystrokes("secondary-= secondary-=");
    cx.run_until_parked();
    assert_eq!(ui.read_with(cx, |ui, _| ui.zoomed), 1.25);
    assert_eq!(
        fs::read_to_string(h.0.join("data/text-size")).unwrap(),
        "1.25"
    );
    // A small window gets what fits.
    cx.simulate_resize(size(px(940.), px(620.)));
    cx.run_until_parked();
    ui.read_with(cx, |ui, _| {
        assert_eq!((ui.zoom_wish, ui.zoomed), (1.25, 1.))
    });
    cx.simulate_keystrokes("secondary-0");
    assert_eq!(ui.read_with(cx, |ui, _| ui.zoom_wish), 1.);
}

#[cfg(target_os = "macos")]
#[test]
fn parts_of_apps_are_not_large_files() {
    assert!(in_app(Path::new("/Applications/X.app/Contents/big.bin")));
    assert!(!in_app(Path::new("/Users/a/Movies/my.application/big.mov")));
    assert!(!in_app(Path::new("/Users/a/Downloads/X.app")));
}
