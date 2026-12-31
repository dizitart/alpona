//! Pictures of every page, drawn off screen. Developer builds only; reads the disk, changes nothing:
//! `ALPONA_SHOTS=out-dir ALPONA_ROOT=folder cargo run --release -F shots`
use super::*;

pub fn shots() {
    let dir = PathBuf::from(std::env::var("ALPONA_SHOTS").unwrap());
    let root =
        PathBuf::from(std::env::var("ALPONA_ROOT").unwrap_or_else(|_| "/Applications".into()));
    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text,
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    cx.allow_parking();
    let data = dir.join("data");
    let win = cx
        .open_window(size(px(side("W", 1180.)), px(side("H", 780.))), |w, cx| {
            cx.new(|cx| Ui::new(alpona_core::home(), data, w, cx))
        })
        .unwrap();
    let shot = |cx: &mut HeadlessAppContext, name: &str| {
        cx.run_until_parked();
        cx.update_window(win.into(), |_, w, _| w.refresh()).unwrap();
        cx.run_until_parked();
        cx.capture_screenshot(win.into())
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
    };
    let ui = cx.update(|cx| win.entity(cx).unwrap());
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        ui.update(cx, |ui, _| ui.still = true)
    });
    shot(&mut cx, "0-welcome");
    cx.update(|cx| ui.update(cx, |ui, cx| ui.show(Page::Smart, cx)));
    shot(&mut cx, "0-smart");
    cx.update(|cx| ui.update(cx, |ui, cx| ui.show(Page::Map, cx)));
    // Halfway through opening a page: petals unfold, colours glide.
    for (name, ms) in [("0-opening-a", 250), ("0-opening-b", 600)] {
        cx.update(|cx| {
            ui.update(cx, |ui, _| {
                ui.still = false;
                ui.entered = Instant::now() - Duration::from_millis(ms);
            })
        });
        shot(&mut cx, name);
    }
    cx.update(|cx| ui.update(cx, |ui, _| ui.still = true));
    let v = system::volume(&root).unwrap();
    cx.update(|cx| ui.update(cx, |ui, cx| ui.scan_volume(v, cx)));
    let scan = cx.update(|cx| ui.read(cx).scan.clone().unwrap());
    std::thread::sleep(Duration::from_millis(1200));
    cx.advance_clock(Duration::from_millis(110));
    shot(&mut cx, "1-scanning");
    while !scan.done.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
    }
    cx.advance_clock(Duration::from_millis(200));
    shot(&mut cx, "2-map");
    cx.update(|cx| {
        ui.update(cx, |ui, cx| {
            ui.relayout();
            ui.hover = ui.rows.first().map(|&r| map::What::Node(r));
            cx.notify();
        })
    });
    shot(&mut cx, "3-map-hover");
    cx.update(|cx| {
        ui.update(cx, |ui, cx| {
            let id = ui.rows[2];
            ui.open_menu(point(px(520.), px(300.)), id, cx);
        })
    });
    shot(&mut cx, "3-map-menu");
    cx.update(|cx| {
        ui.update(cx, |ui, cx| {
            ui.relayout();
            ui.smart_scan(cx);
        })
    });
    shot(&mut cx, "4-smart");
    cx.update(|cx| ui.update(cx, |ui, cx| ui.start_review(cx)));
    shot(&mut cx, "5-review");
    cx.update(|cx| ui.update(cx, |ui, cx| ui.run_review(cx)));
    shot(&mut cx, "6-dry-run-done");
    cx.update(|cx| ui.update(cx, |ui, _| ui.review = None));
    for (i, page) in [
        Page::Large,
        Page::Dupes,
        Page::Apps,
        Page::Startup,
        Page::Care,
        Page::History,
    ]
    .into_iter()
    .enumerate()
    {
        cx.update(|cx| {
            ui.update(cx, |ui, cx| {
                ui.show(page, cx);
            })
        });
        if page == Page::Apps {
            cx.run_until_parked();
            cx.update(|cx| ui.update(cx, |ui, cx| ui.open_app(Some(0), cx)));
        }
        shot(&mut cx, &format!("{}-{page:?}", 7 + i));
    }
}

/// `ALPONA_W` and `ALPONA_H` set the window size.
fn side(name: &str, or: f32) -> f32 {
    std::env::var(format!("ALPONA_{name}"))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(or)
}
