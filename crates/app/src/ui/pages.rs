//! Drawing. No state changes here except through the methods of [`Ui`].
use super::*;
use alpona_core::clean::Action;

#[derive(Clone, Copy)]
struct Theme {
    floor: Hsla,
    panel: Hsla,
    line: Hsla,
    text: Hsla,
    soft: Hsla,
    hover: Hsla,
    /// Kept for the action that frees space.
    accent: Hsla,
    good: Hsla,
    warn: Hsla,
}

fn theme(dark: bool) -> Theme {
    let c = |hex: u32| Hsla::from(rgb(hex));
    if dark {
        Theme {
            floor: c(0x1a1c20),
            panel: c(0x24272d),
            line: c(0x363a42),
            text: c(0xeceae5),
            soft: c(0xa3a7ad),
            hover: c(0x2d3138),
            accent: c(0xc4401f),
            good: c(0x8bc17f),
            warn: c(0xe6b04a),
        }
    } else {
        Theme {
            floor: c(0xf3f4f5),
            panel: c(0xffffff),
            line: c(0xd9dce0),
            text: c(0x1e2126),
            soft: c(0x5b6067),
            hover: c(0xe9ebee),
            accent: c(0xc4401f),
            good: c(0x2f6b27),
            warn: c(0x8a5a00),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style2 {
    Main,
    Plain,
    Quiet,
}

type Cx<'a> = Context<'a, Ui>;

fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}

/// The file name is what people look for, so long paths lose their middle.
fn short(p: &Path, home: &Path) -> String {
    match p.strip_prefix(home) {
        Ok(r) if !r.as_os_str().is_empty() => format!("~/{}", r.display()),
        _ => p.display().to_string(),
    }
}

fn ago(t: i64) -> String {
    let days = (alpona_core::now() - t) / 86400;
    match days {
        i64::MIN..=0 => "today".into(),
        1 => "yesterday".into(),
        2..=59 => format!("{days} days ago"),
        60..=729 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

fn count(n: u64, one: &str) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out} {one}{}", if n == 1 { "" } else { "s" })
}

struct Chip(String, bool);
impl Render for Chip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = theme(self.1);
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(t.panel)
            .border_1()
            .border_color(t.line)
            .text_color(t.text)
            .text_sm()
            .child(self.0.clone())
    }
}
struct Dragged(u32);

impl Ui {
    fn t(&self) -> Theme {
        theme(self.dark)
    }

    fn button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        look: Style2,
        cx: &mut Cx,
        f: impl Fn(&mut Ui, &mut Window, &mut Cx) + 'static,
    ) -> Stateful<Div> {
        let (t, label) = (self.t(), label.into());
        let b = div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .tab_stop(true)
            .focusable()
            .flex_none()
            .px_3()
            .py(px(5.))
            .rounded_md()
            .text_sm()
            .whitespace_nowrap()
            .cursor_pointer()
            .border_1()
            .focus_visible(move |s| s.border_color(t.text))
            .on_click(cx.listener(move |ui, _, window, cx| f(ui, window, cx)))
            .child(label);
        match look {
            Style2::Main => b
                .bg(t.accent)
                .border_color(t.accent)
                .text_color(white())
                .font_weight(FontWeight::SEMIBOLD)
                .hover(move |s| s.bg(t.accent.opacity(0.88))),
            Style2::Plain => b
                .bg(t.panel)
                .border_color(t.line)
                .text_color(t.text)
                .hover(move |s| s.bg(t.hover)),
            Style2::Quiet => b
                .border_color(transparent_black())
                .text_color(t.soft)
                .hover(move |s| s.bg(t.hover).text_color(t.text)),
        }
    }

    /// `None` draws the mixed state.
    fn check(
        &self,
        id: impl Into<ElementId>,
        label: String,
        on: Option<bool>,
        cx: &mut Cx,
        f: impl Fn(&mut Ui, &mut Window, &mut Cx) + 'static,
    ) -> Stateful<Div> {
        let t = self.t();
        let full = on != Some(false);
        div()
            .id(id)
            .role(Role::CheckBox)
            .aria_label(label)
            .aria_toggled(match on {
                Some(true) => Toggled::True,
                Some(false) => Toggled::False,
                None => Toggled::Mixed,
            })
            .tab_stop(true)
            .focusable()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(18.))
            .rounded(px(5.))
            .border_1()
            .border_color(if full { t.text } else { t.soft })
            .when(full, |d| d.bg(t.text))
            .text_color(t.floor)
            .text_size(px(12.))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .focus_visible(move |s| s.border_color(t.accent))
            .child(match on {
                Some(true) => "✓",
                Some(false) => "",
                None => "–",
            })
            .on_click(cx.listener(move |ui, _, window, cx| {
                cx.stop_propagation();
                f(ui, window, cx)
            }))
    }

    fn header(&self, title: &str, sub: impl Into<SharedString>) -> Div {
        let t = self.t();
        col()
            .gap_1()
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_label(title.to_owned())
                    .text_size(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.to_owned()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(t.soft)
                    .max_w(px(640.))
                    .child(sub.into()),
            )
    }

    fn empty(&self, text: impl Into<SharedString>) -> Div {
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_color(self.t().soft)
            .child(text.into())
    }

    fn level(&self, l: Level) -> Div {
        let t = self.t();
        let (name, c) = match l {
            Level::Safe => ("Safe", t.good),
            Level::Review => ("Review", t.soft),
            Level::Careful => ("Careful", t.warn),
        };
        div()
            .flex_none()
            .w(px(58.))
            .text_xs()
            .text_color(c)
            .child(name)
    }

    fn sized(&self, bytes: u64) -> Div {
        div()
            .flex_none()
            .w(px(72.))
            .text_right()
            .text_sm()
            .child(human(bytes))
    }

    /// A line with a checkbox, name, and size that stands for one removable path.
    fn pick_row(
        &self,
        id: impl Into<ElementId>,
        pick: Pick,
        size: u64,
        note: Option<String>,
        locked: bool,
        cx: &mut Cx,
    ) -> Div {
        let t = self.t();
        let on = self.picked.contains_key(&pick.path);
        let path = short(&pick.path, &self.home);
        let p = pick.path.clone();
        let id: ElementId = id.into();
        row()
            .w_full()
            .min_w_0()
            .gap_3()
            .h(px(32.))
            .px_3()
            .rounded_md()
            .hover(move |s| s.bg(t.hover))
            .child(if locked {
                div().size(px(18.)).flex_none().into_any_element()
            } else {
                self.check(
                    (id.clone(), "check"),
                    path.clone(),
                    Some(on),
                    cx,
                    move |ui, _, cx| ui.toggle(pick.clone(), size, cx),
                )
                .into_any_element()
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .text_ellipsis_middle()
                    .child(path),
            )
            .children(note.map(|n| div().flex_none().text_xs().text_color(t.soft).child(n)))
            .child(
                self.button((id, "show"), "Show", Style2::Quiet, cx, move |_, _, cx| {
                    cx.reveal_path(&p)
                }),
            )
            .child(self.sized(size))
    }

    // ------------------------------------------------------------ frame

    fn sidebar(&self, cx: &mut Cx) -> impl IntoElement {
        let t = self.t();
        col()
            .w(px(188.))
            .flex_none()
            .pt(px(56.))
            .pb_4()
            .px_3()
            .gap(px(2.))
            .border_r_1()
            .border_color(t.line)
            .bg(t.panel)
            .children(PAGES.iter().enumerate().map(|(i, &(p, name))| {
                let on = self.page == p;
                div()
                    .id(("page", i))
                    .role(Role::Tab)
                    .aria_label(name)
                    .aria_selected(on)
                    .tab_stop(true)
                    .focusable()
                    .px_3()
                    .py(px(6.))
                    .rounded_md()
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |s| s.border_color(t.text))
                    .text_sm()
                    .cursor_pointer()
                    .text_color(if on { t.text } else { t.soft })
                    .when(on, |d| d.bg(t.hover).font_weight(FontWeight::SEMIBOLD))
                    .hover(move |s| s.text_color(t.text))
                    .on_click(cx.listener(move |ui, _, window, cx| {
                        ui.show(p, cx);
                        window.focus(&ui.focus, cx);
                    }))
                    .child(name)
            }))
            .child(div().flex_1())
            .child(
                row()
                    .id("dry")
                    .role(Role::Switch)
                    .aria_label("Dry run")
                    .aria_toggled(if self.dry {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .tab_stop(true)
                    .focusable()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(if self.dry { t.good } else { t.line })
                    .focus_visible(move |s| s.border_color(t.text))
                    .cursor_pointer()
                    .on_click(cx.listener(|ui, _, _, cx| ui.set_dry(!ui.dry, cx)))
                    .child(
                        div()
                            .flex_none()
                            .w(px(30.))
                            .h(px(18.))
                            .p(px(2.))
                            .rounded_full()
                            .bg(if self.dry { t.good } else { t.soft })
                            .child(
                                div()
                                    .size(px(14.))
                                    .rounded_full()
                                    .bg(t.panel)
                                    .when(self.dry, |d| d.ml(px(12.))),
                            ),
                    )
                    .child(
                        col()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Dry run"),
                            )
                            .child(div().text_xs().text_color(t.soft).child(if self.dry {
                                "Preview only"
                            } else {
                                "Changes are real"
                            })),
                    ),
            )
    }

    fn collector(&self, cx: &mut Cx) -> impl IntoElement {
        let t = self.t();
        let n = self.picked.len() as u64;
        row()
            .id("collector")
            .flex_none()
            .h(px(56.))
            .px_5()
            .gap_3()
            .border_t_1()
            .border_color(t.line)
            .bg(t.panel)
            .drag_over::<Dragged>(move |s, _, _, _| s.bg(t.hover))
            .on_drop(cx.listener(|ui, d: &Dragged, _, cx| {
                let known = ui
                    .node_path(d.0)
                    .is_some_and(|p| ui.picked.contains_key(&p.0));
                if !known {
                    ui.toggle_node(d.0, cx);
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(if n == 0 { t.soft } else { t.text })
                    .child(match (&self.note, n) {
                        (Some(note), _) => note.clone(),
                        (_, 0) => {
                            "Drag items here, or tick them, to collect what you want to remove."
                                .into()
                        }
                        _ => format!("{} chosen, {}", count(n, "item"), human(self.picked_size())),
                    }),
            )
            .when(self.note.is_some(), |d| {
                d.child(
                    self.button("note-ok", "OK", Style2::Quiet, cx, |ui, _, cx| {
                        ui.note = None;
                        cx.notify();
                    }),
                )
            })
            .when(n > 0, |d| {
                d.child(
                    self.button("clear", "Clear", Style2::Quiet, cx, |ui, _, cx| {
                        ui.picked.clear();
                        cx.notify();
                    }),
                )
                .child(self.button(
                    "review",
                    "Review…",
                    Style2::Main,
                    cx,
                    |ui, _, cx| ui.start_review(cx),
                ))
            })
    }

    // ------------------------------------------------------------ disk map

    fn welcome(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        col()
            .flex_1()
            .p_8()
            .gap_6()
            .child(self.header("Where did the space go?", "Pick a disk to draw its map. Scanning only reads; nothing is changed."))
            .when(!self.access, |d| {
                d.child(
                    row()
                        .gap_4()
                        .p_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(t.warn)
                        .child(col().flex_1().min_w_0().gap_1().child(div().font_weight(FontWeight::SEMIBOLD).child("Alpona cannot see every folder yet")).child(
                            div().text_sm().text_color(t.soft).child("Turn on Alpona under Full Disk Access. Without it, macOS hides Mail, Safari, the Trash and other folders, and may ask about each one."),
                        ))
                        .child(self.button("access", "Open settings", Style2::Plain, cx, |_, _, cx| {
                            cx.open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
                        })),
                )
            })
            .child(col().gap_3().children(self.volumes.iter().enumerate().map(|(i, v)| {
                let (used, v2) = (v.total - v.free, v.clone());
                let share = used as f32 / v.total.max(1) as f32;
                row()
                    .gap_5()
                    .p_4()
                    .rounded_lg()
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.line)
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .child(row().justify_between().child(div().font_weight(FontWeight::SEMIBOLD).child(v.name.clone())).child(div().text_sm().text_color(t.soft).child(format!("{} free of {}", human(v.free), human(v.total)))))
                            .child(div().h(px(8.)).w_full().rounded_full().bg(t.hover).child(div().h_full().rounded_full().w(relative(share)).bg(map::pigment(if share > 0.9 { 1 } else { 2 + i })))),
                    )
                    .child(self.button(("scan", i), "Scan", if i == 0 { Style2::Main } else { Style2::Plain }, cx, move |ui, _, cx| ui.scan_volume(v2.clone(), cx)))
            })))
            .child(self.button("folder", "Scan a folder…", Style2::Quiet, cx, |_, _, cx| {
                let ask = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Scan".into()) });
                cx.spawn(async move |ui, cx| {
                    if let Ok(Ok(Some(p))) = ask.await {
                        let path = p[0].clone();
                        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        // No capacity: "hidden space" has no meaning for one folder.
                        ui.update(cx, |ui, cx| ui.scan_volume(Volume { path, name, total: 0, free: 0 }, cx)).ok();
                    }
                })
                .detach();
            }).self_start())
            .into_any_element()
    }

    fn the_map(&mut self, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let zoom = self.zoom.and_then(|(z, start)| {
            let k = start.elapsed().as_secs_f32() / 0.24;
            (k < 1.).then_some(map::Zoom { t: k, ..z })
        });
        if zoom.is_none() {
            self.zoom = None;
        }
        let scanning = self.scanning();
        if zoom.is_some() || (scanning && !self.still) {
            window.request_animation_frame();
        }
        let sweep = scanning.then(|| {
            if self.still {
                0.
            } else {
                (self.started.elapsed().as_secs_f32() / 1.6).fract()
            }
        });
        let look = map::Look {
            hover: self.hover,
            zoom,
            sweep,
            ink: t.text,
        };
        let (arcs, cell) = (self.arcs.clone(), self.map_bounds.clone());

        let (title, size, picked) = {
            let tree = self.scan.as_ref().unwrap().tree();
            let picked: Vec<bool> = if self.picked.is_empty() {
                vec![false; arcs.len()]
            } else {
                arcs.iter().map(|a| matches!(a.what, map::What::Node(n) if self.picked.contains_key(&tree.path(n)))).collect()
            };
            let mid = match self.hover {
                Some(map::What::Node(n)) if (n as usize) < tree.nodes.len() => (
                    tree.nodes[n as usize].name.to_string_lossy().into_owned(),
                    tree.nodes[n as usize].size,
                ),
                Some(map::What::Hidden) => ("Hidden space".into(), self.hidden(&tree)),
                Some(map::What::Rest(n)) => ("Smaller items".into(), {
                    let shown: u64 = arcs
                        .iter()
                        .filter_map(|a| {
                            if let map::What::Node(c) = a.what {
                                Some(c)
                            } else {
                                None
                            }
                        })
                        .filter(|&c| tree.nodes[c as usize].parent == n)
                        .map(|c| tree.nodes[c as usize].size)
                        .sum();
                    tree.nodes[n as usize].size.saturating_sub(shown)
                }),
                _ => (
                    if self.at == 0 {
                        self.scanned
                            .as_ref()
                            .map_or(String::new(), |v| v.name.clone())
                    } else {
                        tree.nodes[self.at as usize]
                            .name
                            .to_string_lossy()
                            .into_owned()
                    },
                    tree.nodes[self.at as usize].size,
                ),
            };
            (mid.0, mid.1, picked)
        };
        let label = format!(
            "Ring map of {title}, {}. The list beside it has the same items.",
            human(size)
        );
        div()
            .id("map")
            .role(Role::Image)
            .aria_label(label)
            .relative()
            .flex_1()
            .min_w(px(320.))
            .h_full()
            .on_mouse_move(cx.listener(|ui, e: &MouseMoveEvent, _, cx| {
                let h = map::hit(&ui.arcs, ui.map_bounds.get(), e.position).flatten();
                if h != ui.hover {
                    ui.hover = h;
                    if let Some(map::What::Node(n)) = h
                        && let Some(i) = ui.rows.iter().position(|&r| r == n)
                    {
                        ui.cursor = i;
                        ui.list.scroll_to_item(i, ScrollStrategy::Nearest);
                    }
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|ui, e: &MouseDownEvent, window, cx| {
                    window.focus(&ui.focus, cx);
                    match map::hit(&ui.arcs, ui.map_bounds.get(), e.position) {
                        Some(None) => ui.up(cx),
                        Some(Some(map::What::Node(n))) => ui.go(n, cx),
                        _ => {}
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|ui, e: &MouseDownEvent, _, cx| {
                    if let Some(Some(map::What::Node(n))) =
                        map::hit(&ui.arcs, ui.map_bounds.get(), e.position)
                    {
                        ui.toggle_node(n, cx);
                    }
                }),
            )
            .child(
                canvas(
                    move |b, _, _| cell.set(b),
                    move |b, _, window, _| map::paint(&arcs, &picked, &look, b, window),
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(
                col()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .child(
                        col()
                            .w(px(112.))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(21.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(human(size)),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .text_center()
                                    .text_xs()
                                    .text_color(t.soft)
                                    .truncate()
                                    .child(title),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn map_page(&mut self, window: &mut Window, cx: &mut Cx) -> AnyElement {
        if self.scan.is_none() {
            return self.welcome(cx);
        }
        let t = self.t();
        let map = self.the_map(window, cx);
        let scan = self.scan.clone().unwrap();
        let (crumbs, small, hidden) = {
            let tree = scan.tree();
            let mut v = Vec::new();
            let mut at = self.at;
            while at != 0 {
                v.push((
                    at,
                    tree.nodes[at as usize].name.to_string_lossy().into_owned(),
                ));
                at = tree.nodes[at as usize].parent;
            }
            v.push((
                0,
                self.scanned
                    .as_ref()
                    .map_or("Disk".into(), |v| v.name.clone()),
            ));
            v.reverse();
            let n = &tree.nodes[self.at as usize];
            (
                v,
                (n.small, n.small_files),
                if self.at == 0 { self.hidden(&tree) } else { 0 },
            )
        };
        let scanning = self.scanning();
        let locked = scan.unreadable.lock().unwrap().len();
        let skip = crumbs.len().saturating_sub(4);
        let status = if scanning {
            format!("Scanning: {}", count(scan.files.load(Relaxed), "file"))
        } else {
            count(scan.files.load(Relaxed), "file")
        };
        let typing = self.search_focus.is_focused(window);
        let search = row()
            .id("search")
            .role(Role::SearchInput)
            .aria_label("Search by name")
            .aria_value(self.query.clone())
            .track_focus(&self.search_focus)
            .tab_stop(true)
            .h(px(30.))
            .px_3()
            .rounded_md()
            .border_1()
            .border_color(if typing { t.text } else { t.line })
            .bg(t.panel)
            .text_sm()
            .cursor_text()
            .on_click(cx.listener(|ui, _, window, cx| window.focus(&ui.search_focus, cx)))
            .child(if self.query.is_empty() {
                div()
                    .text_color(t.soft)
                    .child(if typing { "|" } else { "Search by name" })
            } else {
                div()
                    .truncate()
                    .child(format!("{}{}", self.query, if typing { "|" } else { "" }))
            });
        let list = uniform_list(
            "rows",
            self.rows.len(),
            cx.processor(|ui, range, _, cx| ui.map_rows(range, cx)),
        )
        .track_scroll(&self.list)
        .flex_1()
        .min_h_0();
        row()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .p_5()
                    .gap_3()
                    .child(
                        row()
                            .gap_1()
                            .child(self.button("disks", "Disks", Style2::Quiet, cx, |ui, _, cx| {
                                ui.stop_scan();
                                ui.scan = None;
                                ui.volumes = system::volumes();
                                cx.notify();
                            }))
                            .children(crumbs.into_iter().skip(skip).map(|(id, name)| {
                                row().min_w_0().child(div().text_color(t.soft).child("›")).child(self.button(("crumb", id), name, Style2::Quiet, cx, move |ui, _, cx| ui.go(id, cx)).min_w_0().flex_shrink_1().truncate())
                            })),
                    )
                    .child(map),
            )
            .child(
                col()
                    .w(px(372.))
                    .flex_none()
                    .min_h_0()
                    .pt_5()
                    .pr_4()
                    .pb_3()
                    .gap_2()
                    .child(search)
                    .child(list)
                    .when(small.0 > 0 && self.query.is_empty(), |d| {
                        d.child(row().px_3().py_1().text_sm().text_color(t.soft).child(div().flex_1().child(format!("{} under 1 MB", count(small.1 as u64, "file")))).child(self.sized(small.0)))
                    })
                    .when(hidden > 0, |d| {
                        d.child(
                            col()
                                .p_3()
                                .gap_1()
                                .rounded_md()
                                .bg(t.panel)
                                .border_1()
                                .border_color(t.line)
                                .child(row().justify_between().text_sm().font_weight(FontWeight::SEMIBOLD).child("Hidden space").child(human(hidden)))
                                .child(div().text_xs().text_color(t.soft).child(format!(
                                    "Used, but in no folder Alpona could read: system volumes, swap, search indexes{}{}.",
                                    if self.snapshots > 0 { format!(", {}", count(self.snapshots as u64, "Time Machine snapshot")) } else { String::new() },
                                    if locked > 0 { format!(", {}", count(locked as u64, "locked folder")) } else { String::new() }
                                )))
                                .when(locked > 0, |d| d.child(self.button("locked", "Measure locked folders…", Style2::Quiet, cx, |ui, _, cx| ui.measure_locked(cx)).self_start())),
                        )
                    })
                    .child(row().justify_between().px_3().text_xs().text_color(t.soft).child(status).child(if scanning {
                        self.button("stop", "Stop", Style2::Quiet, cx, |ui, _, _| ui.stop_scan())
                    } else {
                        self.button("again", "Scan again", Style2::Quiet, cx, |ui, _, cx| {
                            if let Some(v) = ui.scanned.clone() {
                                ui.scan_volume(v, cx);
                            }
                        })
                    })),
            )
            .into_any_element()
    }

    fn map_rows(&mut self, range: std::ops::Range<usize>, cx: &mut Cx) -> Vec<AnyElement> {
        let t = self.t();
        let Some(scan) = self.scan.clone() else {
            return vec![];
        };
        let tree = scan.tree();
        let top = self
            .rows
            .first()
            .map_or(1, |&r| tree.nodes[r as usize].size.max(1));
        range
            .filter_map(|i| {
                let id = *self.rows.get(i)?;
                let n = &tree.nodes[id as usize];
                let (path, name, dir) = (
                    tree.path(id),
                    n.name.to_string_lossy().into_owned(),
                    n.kind == Kind::Dir,
                );
                let on = self.picked.contains_key(&path);
                let color = self
                    .arcs
                    .iter()
                    .find(|a| a.what == map::What::Node(id))
                    .map_or(map::grey(self.dark), |a| a.color);
                let label = format!("{name}, {}", human(n.size));
                let (drag, dark) = (name.clone(), self.dark);
                Some(
                    row()
                        .id(("row", id))
                        .role(Role::ListItem)
                        .aria_label(label.clone())
                        .h(px(34.))
                        .w_full()
                        .px_3()
                        .gap_3()
                        .rounded_md()
                        .cursor_pointer()
                        .when(self.cursor == i, |d| d.bg(t.hover))
                        .on_mouse_move(cx.listener(move |ui, _, _, cx| {
                            if ui.cursor != i || ui.hover != Some(map::What::Node(id)) {
                                (ui.cursor, ui.hover) = (i, Some(map::What::Node(id)));
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |ui, _, window, cx| {
                            window.focus(&ui.focus, cx);
                            if dir {
                                ui.go(id, cx)
                            } else {
                                ui.toggle_node(id, cx)
                            }
                        }))
                        .on_drag(Dragged(id), move |_, _, _, cx| {
                            cx.new(|_| Chip(drag.clone(), dark))
                        })
                        .child(
                            self.check(("pick", id), label, Some(on), cx, move |ui, _, cx| {
                                ui.toggle_node(id, cx)
                            }),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(3.))
                                .child(div().text_sm().truncate().child(if dir {
                                    format!("{name}  ›")
                                } else {
                                    name
                                }))
                                .child(
                                    div()
                                        .h(px(3.))
                                        .rounded_full()
                                        .bg(color)
                                        .w(relative((n.size as f32 / top as f32).max(0.01))),
                                ),
                        )
                        .child(self.sized(n.size))
                        .into_any_element(),
                )
            })
            .collect()
    }

    // ------------------------------------------------------------ other pages

    fn page(&self, id: &'static str) -> Stateful<Div> {
        col().id(id).flex_1().min_h_0().p_8().gap_5()
    }

    fn smart_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let page = self.page("smart").overflow_y_scroll();
        let found = match &self.junk {
            Load::None => {
                return page
                    .child(self.header("Smart Scan", "Finds caches, logs, old installers and build leftovers. You see every item before anything happens."))
                    .child(self.button("go", "Start Smart Scan", Style2::Main, cx, |ui, _, cx| ui.smart_scan(cx)).self_start())
                    .into_any_element();
            }
            Load::Busy => {
                return page
                    .child(self.header("Smart Scan", ""))
                    .child(self.empty("Looking for items that are safe to remove…"))
                    .into_any_element();
            }
            Load::Ready(f) => f,
        };
        let total: u64 = found.iter().map(Found::size).sum();
        let sub = format!(
            "{} found. Items marked Safe are rebuilt by their apps, so they are ticked already.{}",
            human(total),
            if self.scanning() {
                " The disk scan is still running."
            } else {
                ""
            }
        );
        let mut groups: Vec<&str> = Vec::new();
        for f in found {
            if !groups.contains(&f.rule.group.as_str()) {
                groups.push(&f.rule.group);
            }
        }
        page.child(
            row()
                .justify_between()
                .items_start()
                .child(self.header("Smart Scan", sub))
                .child(
                    self.button("again", "Scan again", Style2::Plain, cx, |ui, _, cx| {
                        ui.smart_scan(cx)
                    }),
                ),
        )
        .children(groups.into_iter().map(|g| {
            col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.soft)
                        .child(g.to_owned()),
                )
                .child(
                    col()
                        .rounded_lg()
                        .border_1()
                        .border_color(t.line)
                        .bg(t.panel)
                        .children(
                            found
                                .iter()
                                .filter(|f| f.rule.group == g)
                                .map(|f| self.rule_card(f, cx)),
                        ),
                )
        }))
        .into_any_element()
    }

    fn rule_card(&self, f: &Found, cx: &mut Cx) -> Div {
        let t = self.t();
        let (id, open) = (f.rule.id.clone(), self.open_rules.contains(&f.rule.id));
        let on = f
            .hits
            .iter()
            .filter(|h| self.picked.contains_key(&h.path))
            .count();
        let state = if on == 0 {
            Some(false)
        } else if on == f.hits.len() {
            Some(true)
        } else {
            None
        };
        let picks = rule_picks(f);
        let key = ElementId::Name(id.clone().into());
        col()
            .child(
                row()
                    .gap_3()
                    .p_3()
                    .child(if f.busy.is_some() {
                        div().size(px(18.)).flex_none().into_any_element()
                    } else {
                        self.check(
                            (key.clone(), "all"),
                            f.rule.name.clone(),
                            state,
                            cx,
                            move |ui, _, cx| ui.set_all(picks.clone(), state != Some(true), cx),
                        )
                        .into_any_element()
                    })
                    .child(self.level(f.rule.level))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(f.rule.name.clone()),
                            )
                            .child(div().text_xs().text_color(t.soft).child(match &f.busy {
                                Some(app) => format!("Quit {app} first. {}", f.rule.why),
                                None => f.rule.why.clone(),
                            })),
                    )
                    .child(self.button(
                        (key.clone(), "open"),
                        if open {
                            "Hide items".to_owned()
                        } else {
                            count(f.hits.len() as u64, "item")
                        },
                        Style2::Quiet,
                        cx,
                        move |ui, _, cx| {
                            if !ui.open_rules.remove(&id) {
                                ui.open_rules.insert(id.clone());
                            }
                            cx.notify();
                        },
                    ))
                    .child(self.sized(f.size())),
            )
            .when(open, |d| {
                // ponytail: the 200 largest are listed; the rest still count and show in the review.
                let shown = f.hits.iter().enumerate().take(200).map(|(i, h)| {
                    let pick = Pick {
                        path: h.path.clone(),
                        reason: f.rule.name.clone(),
                        level: f.rule.level,
                        keep: None,
                    };
                    self.pick_row(
                        (key.clone(), i.to_string()),
                        pick,
                        h.measure.size,
                        Some(ago(h.measure.newest)),
                        f.busy.is_some(),
                        cx,
                    )
                });
                d.child(col().pb_2().pl_6().children(shown))
            })
    }

    fn large_page(&self, cx: &mut Cx) -> AnyElement {
        let page = self.page("large").child(self.header("Large and old files", "Your biggest files, by when you last opened or changed them. System files are left out."));
        if !self.scan.as_ref().is_some_and(|s| s.done.load(Relaxed)) {
            return page.child(self.need_scan(cx)).into_any_element();
        }
        let sizes = [
            (50_000_000, "Over 50 MB"),
            (500_000_000, "Over 500 MB"),
            (2_000_000_000, "Over 2 GB"),
        ];
        let ages = [
            (0, "Any age"),
            (180, "Unused 6 months"),
            (365, "Unused a year"),
        ];
        let sum: u64 = self.large.iter().map(|b| b.size).sum();
        page.child(
            row()
                .gap_1()
                .children(sizes.into_iter().enumerate().map(|(i, (v, name))| {
                    self.choice(("size", i), name, self.min_size == v, cx, move |ui| {
                        ui.min_size = v
                    })
                }))
                .child(div().w_4())
                .children(ages.into_iter().enumerate().map(|(i, (v, name))| {
                    self.choice(("age", i), name, self.min_days == v, cx, move |ui| {
                        ui.min_days = v
                    })
                }))
                .child(div().flex_1())
                .child(div().text_sm().text_color(self.t().soft).child(format!(
                    "{}, {}",
                    count(self.large.len() as u64, "file"),
                    human(sum)
                ))),
        )
        .child(if self.large.is_empty() {
            self.empty("No files match.").into_any_element()
        } else {
            uniform_list(
                "large-list",
                self.large.len(),
                cx.processor(|ui, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|i| {
                            ui.pick_row(
                                ("large", i),
                                Pick::chosen(&ui.large[i].path),
                                ui.large[i].size,
                                Some(ago(ui.large[i].used)),
                                false,
                                cx,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0()
            .into_any_element()
        })
        .into_any_element()
    }

    fn choice(
        &self,
        id: impl Into<ElementId>,
        name: &'static str,
        on: bool,
        cx: &mut Cx,
        f: impl Fn(&mut Ui) + 'static,
    ) -> Stateful<Div> {
        self.button(
            id,
            name,
            if on { Style2::Plain } else { Style2::Quiet },
            cx,
            move |ui, _, cx| {
                f(ui);
                ui.refresh_large();
                cx.notify();
            },
        )
        .aria_selected(on)
    }

    fn need_scan(&self, cx: &mut Cx) -> Div {
        let d = self.empty("").flex_col().gap_4();
        if self.scanning() {
            return d.child("Waiting for the disk scan to finish…");
        }
        d.child("This page uses the disk scan.").child(self.button(
            "scan-first",
            "Scan the startup disk",
            Style2::Main,
            cx,
            |ui, _, cx| {
                if let Some(v) = ui.volumes.first().cloned() {
                    ui.scan_volume(v, cx);
                }
            },
        ))
    }

    fn dupes_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let page = self.page("dupes").overflow_y_scroll();
        let head = self.header("Duplicates", "Files of 1 MB or more in your home folder with exactly the same content. Alpona always keeps at least one copy.");
        if !self.scan.as_ref().is_some_and(|s| s.done.load(Relaxed)) {
            return page
                .child(head)
                .child(self.need_scan(cx))
                .into_any_element();
        }
        let groups = match &self.dupes {
            Load::None => {
                return page
                    .child(head)
                    .child(
                        self.button("find", "Find duplicates", Style2::Main, cx, |ui, _, cx| {
                            ui.find_dupes(cx)
                        })
                        .self_start(),
                    )
                    .into_any_element();
            }
            Load::Busy => {
                return page
                    .child(head)
                    .child(self.empty(format!(
                        "Comparing files: {} read",
                        human(self.dupes_read.load(Relaxed))
                    )))
                    .child(
                        self.button("stop", "Stop", Style2::Plain, cx, |ui, _, _| {
                            ui.dupes_stop.store(true, Relaxed)
                        })
                        .self_center(),
                    )
                    .into_any_element();
            }
            Load::Ready(g) => g,
        };
        let extra: u64 = groups
            .iter()
            .map(|g| g.size * (g.files.len() as u64 - 1))
            .sum();
        page.child(head)
            .child(
                row()
                    .gap_2()
                    .child(div().flex_1().text_sm().text_color(t.soft).child(format!("{}, {} in extra copies. Copies that share storage may free less; the review shows the real figure.", count(groups.len() as u64, "group"), human(extra))))
                    .child(self.button("keep-oldest", "Tick all but the oldest", Style2::Plain, cx, |ui, _, cx| {
                        let Load::Ready(g) = &ui.dupes else { return };
                        let picks = g.iter().flat_map(|g| g.files[1..].iter().map(|f| (Pick { reason: "Duplicate".into(), ..Pick::chosen(f) }, g.size))).collect();
                        ui.set_all(picks, true, cx);
                    }))
                    .child(self.button("again", "Find again", Style2::Quiet, cx, |ui, _, cx| ui.find_dupes(cx))),
            )
            .when(groups.is_empty(), |d| d.child(self.empty("No duplicates found.")))
            // ponytail: draws the 200 largest groups; use a virtual list if people need more at once.
            .children(groups.iter().take(200).enumerate().map(|(g, group)| {
                col()
                    .p_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .child(div().px_3().py_1().text_xs().text_color(t.soft).child(format!("{} copies of {}", group.files.len(), human(group.size))))
                    .children(group.files.iter().enumerate().map(|(i, f)| {
                        let pick = Pick { reason: "Duplicate".into(), ..Pick::chosen(f) };
                        self.pick_row((ElementId::Name(format!("dupe-{g}").into()), i.to_string()), pick, group.size, (i == 0).then(|| "oldest".into()), false, cx)
                    }))
            }))
            .into_any_element()
    }

    fn apps_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let page = self.page("apps").child(self.header("Apps", "Remove an app together with the files it left around your Mac. Untick the app itself to reset it instead. Apple’s own apps are not listed."));
        let Load::Ready(all) = &self.apps else {
            return page
                .child(self.empty("Reading your apps…"))
                .into_any_element();
        };
        let line = |on: bool, id: usize| {
            row()
                .id(("app", id))
                .role(Role::ListItem)
                .tab_stop(true)
                .focusable()
                .flex_none()
                .gap_3()
                .h(px(46.))
                .px_3()
                .rounded_md()
                .cursor_pointer()
                .border_1()
                .border_color(transparent_black())
                .focus_visible(move |s| s.border_color(t.text))
                .when(on, |d| d.bg(t.hover))
                .hover(move |s| s.bg(t.hover))
        };
        let left = col()
            .id("app-list")
            .w(px(300.))
            .flex_none()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                line(
                    self.app.is_none() && !matches!(self.parts, Load::None),
                    usize::MAX,
                )
                .aria_label("Leftovers of removed apps")
                .on_click(cx.listener(|ui, _, _, cx| ui.open_app(None, cx)))
                .child(div().text_sm().child("Leftovers of removed apps")),
            )
            .children(all.iter().enumerate().map(|(i, a)| {
                line(self.app == Some(i), i)
                    .aria_label(format!("{}, {}", a.name, human(a.size)))
                    .on_click(cx.listener(move |ui, _, _, cx| ui.open_app(Some(i), cx)))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().truncate().child(a.name.clone()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(t.soft)
                                    .truncate()
                                    .child(a.version.clone()),
                            ),
                    )
                    .child(self.sized(a.size))
            }));
        let right = col()
            .id("app-parts")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .gap_1()
            .rounded_lg()
            .bg(t.panel)
            .border_1()
            .border_color(t.line);
        let right =
            match &self.parts {
                Load::None => right.child(self.empty("Choose an app to see its files.")),
                Load::Busy => right.child(self.empty("Looking for its files…")),
                Load::Ready(v) => {
                    let trusted: Vec<_> = v
                        .iter()
                        .filter(|p| p.0.level == Level::Safe)
                        .cloned()
                        .collect();
                    let on = trusted.iter().all(|p| self.picked.contains_key(&p.0.path));
                    right
                        .when(self.app_busy, |d| {
                            d.child(
                                div().p_2().text_sm().text_color(t.warn).child(
                                    "This app is running. Quit it, then select it here again.",
                                ),
                            )
                        })
                        .when(!trusted.is_empty() && !self.app_busy, |d| {
                            d.child(
                            row()
                                .p_2()
                                .justify_between()
                                .child(div().text_sm().text_color(t.soft).child(
                                    "Ticking all takes the app and the data that carries its ID.",
                                ))
                                .child(self.button(
                                    "all",
                                    if on { "Untick all" } else { "Tick all" },
                                    Style2::Plain,
                                    cx,
                                    move |ui, _, cx| ui.set_all(trusted.clone(), !on, cx),
                                )),
                        )
                        })
                        .when(v.is_empty(), |d| d.child(self.empty("Nothing found.")))
                        .children(v.iter().enumerate().map(|(i, (p, size))| {
                            self.pick_row(
                                ("part", i),
                                p.clone(),
                                *size,
                                Some(p.reason.clone()),
                                self.app_busy,
                                cx,
                            )
                        }))
                }
            };
        page.child(
            row()
                .flex_1()
                .min_h_0()
                .items_stretch()
                .gap_4()
                .child(left)
                .child(right),
        )
        .into_any_element()
    }

    fn startup_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let page = self
            .page("startup")
            .overflow_y_scroll()
            .child(row().justify_between().items_start().child(self.header("Startup items", "Background programs that start by themselves. Turning one off takes effect at the next login, and you can turn it on again here.")).child(
                self.button("login", "Login Items settings", Style2::Plain, cx, |_, _, cx| cx.open_url("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")),
            ));
        let Load::Ready(v) = &self.startup else {
            return page
                .child(self.empty("Reading startup items…"))
                .into_any_element();
        };
        if v.is_empty() {
            return page
                .child(self.empty("Nothing starts by itself."))
                .into_any_element();
        }
        page.child(
            col()
                .rounded_lg()
                .border_1()
                .border_color(t.line)
                .bg(t.panel)
                .children(v.iter().enumerate().map(|(i, s)| {
                    row()
                        .gap_4()
                        .p_3()
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .truncate()
                                        .child(s.label.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(t.soft)
                                        .text_ellipsis_middle()
                                        .child(s.program.clone()),
                                ),
                        )
                        .child(div().flex_none().text_xs().text_color(t.soft).child(
                            match (s.enabled, s.system) {
                                (true, true) => "On, for all users",
                                (true, false) => "On",
                                (false, _) => "Off",
                            },
                        ))
                        .when(!s.system, |d| {
                            d.child(self.button(
                                ("startup", i),
                                if s.enabled { "Turn off" } else { "Turn on" },
                                Style2::Plain,
                                cx,
                                move |ui, _, cx| ui.switch_startup(i, cx),
                            ))
                        })
                })),
        )
        .into_any_element()
    }

    fn care_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        self.page("care")
            .overflow_y_scroll()
            .child(self.header("Maintenance", "Tools that come with macOS or apps you installed. Run one when you have the problem it describes; none of them need running regularly."))
            .child(col().gap_3().children(system::tasks().into_iter().enumerate().map(|(i, task)| {
                let state = self.task.as_ref().filter(|x| x.0 == task.name).map(|x| &x.1);
                col()
                    .gap_2()
                    .p_4()
                    .rounded_lg()
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .child(
                        row()
                            .gap_4()
                            .child(col().flex_1().min_w_0().child(div().text_sm().font_weight(FontWeight::MEDIUM).child(task.name)).child(div().text_xs().text_color(t.soft).child(format!("{}{}", task.why, if task.admin { " Asks for an administrator password." } else { "" }))))
                            .when(!matches!(state, Some(Load::Busy)), |d| {
                                d.child(self.button(("task", i), "Run", Style2::Plain, cx, move |ui, _, cx| {
                                    if let Some(task) = system::tasks().into_iter().nth(i) {
                                        ui.run_task(task, cx);
                                    }
                                }))
                            }),
                    )
                    .children(state.map(|s| {
                        let (text, c) = match s {
                            Load::Ready(Ok(x)) if x.is_empty() => ("Done.".to_owned(), t.good),
                            Load::Ready(Ok(x)) => (x.chars().take(400).collect(), t.good),
                            Load::Ready(Err(x)) => (x.chars().take(400).collect(), t.warn),
                            _ => ("Running…".to_owned(), t.soft),
                        };
                        div().text_xs().text_color(c).child(text)
                    }))
            })))
            .into_any_element()
    }

    fn history_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let page = self.page("history").overflow_y_scroll().child(self.header("History", "Everything Alpona removed from this Mac. Items in the Trash can go back to where they were."));
        if self.history.is_empty() {
            return page
                .child(self.empty("Nothing has been removed yet."))
                .into_any_element();
        }
        page.child(
            col().children(self.history.iter().take(500).enumerate().map(|(i, r)| {
                let o = &r.outcome;
                let back = o.status == Status::Done && o.trashed_to.is_some() && !o.path.exists();
                row()
                    .gap_3()
                    .h(px(34.))
                    .px_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_ellipsis_middle()
                            .child(short(&o.path, &self.home)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(if o.status == Status::Failed {
                                t.warn
                            } else {
                                t.soft
                            })
                            .child(format!("{}, {}", said(o), ago(r.time))),
                    )
                    .when(back, |d| {
                        d.child(self.button(
                            ("back", i),
                            "Put back",
                            Style2::Quiet,
                            cx,
                            move |ui, _, cx| ui.put_back(i, cx),
                        ))
                    })
                    .child(self.sized(o.freed))
            })),
        )
        .into_any_element()
    }

    // ------------------------------------------------------------ review sheet

    fn review_sheet(&self, r: &Review, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let sheet = col()
            .id("sheet")
            .role(Role::Dialog)
            .aria_label("Review")
            .occlude()
            .w(px(820.))
            .h(px(600.))
            .max_h(relative(0.92))
            .p_6()
            .gap_4()
            .rounded_xl()
            .bg(t.floor)
            .border_1()
            .border_color(t.line)
            .shadow_lg();
        let wrap = |s: Stateful<Div>| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(black().opacity(0.45))
                .occlude()
                .child(s)
                .into_any_element()
        };
        let Load::Ready(plan) = &r.plan else {
            return wrap(
                sheet
                    .child(self.header("Review", "Measuring what would be removed…"))
                    .child(div().flex_1())
                    .child(
                        self.button("close", "Cancel", Style2::Plain, cx, |ui, w, cx| {
                            ui.close_review(w, cx)
                        })
                        .self_end(),
                    ),
            );
        };
        let trash = plan
            .items
            .iter()
            .filter(|i| i.action == Action::Trash)
            .count() as u64;
        let gone = plan.items.len() as u64 - trash;
        let all_gone = trash == 0;
        let admin = plan.items.iter().filter(|i| i.needs_admin).count() as u64;
        let (title, sub) = match &r.outcomes {
            None => {
                let mut s = String::new();
                if trash > 0 {
                    s += &format!(
                        "{} would move to the Trash, which frees space once you empty it. ",
                        count(trash, "item")
                    );
                }
                if gone > 0 {
                    s += &format!("{} would be deleted permanently. ", count(gone, "item"));
                }
                if admin > 0 {
                    s += &format!("{} need an administrator password. ", count(admin, "item"));
                }
                (
                    format!("Frees at least {}", human(plan.freed())),
                    if plan.items.is_empty() {
                        "Nothing here can be removed.".into()
                    } else {
                        s + "Nothing has been changed yet."
                    },
                )
            }
            Some(v) => {
                let n = |s| v.iter().filter(|o| o.status == s).count() as u64;
                let sum: u64 = v.iter().map(|o| o.freed).sum();
                let left = n(Status::Skipped) + n(Status::Failed);
                let left = if left > 0 {
                    format!(
                        " {} left in place, with the reason below.",
                        count(left, "item")
                    )
                } else {
                    String::new()
                };
                if n(Status::WouldDo) > 0 || self.dry {
                    (
                        "Dry run finished".to_owned(),
                        format!(
                            "Every check ran and nothing was changed. {} would be removed, freeing at least {}.{left}",
                            count(n(Status::WouldDo), "item"),
                            human(sum)
                        ),
                    )
                } else {
                    (
                        "Finished".to_owned(),
                        format!(
                            "{} removed, {}.{left}",
                            count(n(Status::Done), "item"),
                            human(sum)
                        ),
                    )
                }
            }
        };
        let list = col()
            .id("plan")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .rounded_lg()
            .border_1()
            .border_color(t.line)
            .bg(t.panel)
            .p_2();
        let line = |path: &Path, note: String, c: Hsla, size: u64| {
            row()
                .gap_3()
                .h(px(28.))
                .flex_none()
                .px_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_ellipsis_middle()
                        .child(short(path, &self.home)),
                )
                .child(
                    div()
                        .flex_none()
                        .max_w(px(330.))
                        .truncate()
                        .text_xs()
                        .text_color(c)
                        .child(note),
                )
                .child(self.sized(size))
        };
        const MOST: usize = 300;
        let list = match &r.outcomes {
            Some(v) => list.children(v.iter().take(MOST).map(|o| {
                let bad = matches!(o.status, Status::Failed | Status::Skipped);
                let note = if o.detail.is_empty() {
                    said(o).to_owned()
                } else {
                    format!("{}: {}", said(o), o.detail)
                };
                line(&o.path, note, if bad { t.warn } else { t.good }, o.freed)
            })),
            None => list
                .children(
                    plan.refused
                        .iter()
                        .take(MOST)
                        .map(|(p, why)| line(p, format!("Stays: {why}"), t.warn, 0)),
                )
                .children(plan.items.iter().take(MOST).map(|i| {
                    let how = if i.action == Action::Trash {
                        "Trash"
                    } else {
                        "Delete"
                    };
                    let clone = if i.measure.freed < i.measure.size {
                        format!(", shares {}", human(i.measure.size - i.measure.freed))
                    } else {
                        String::new()
                    };
                    line(
                        &i.path,
                        format!("{} → {how}{clone}", i.reason),
                        if i.level == Level::Careful || i.action == Action::Delete {
                            t.warn
                        } else {
                            t.soft
                        },
                        i.measure.freed,
                    )
                }))
                .when(plan.items.len() > MOST, |d| {
                    d.child(div().p_2().text_xs().text_color(t.soft).child(format!(
                        "and {} more. Save the list to see all.",
                        plan.items.len() - MOST
                    )))
                }),
        };
        let foot = row().gap_2();
        let foot = if r.running {
            foot.child(div().flex_1().text_sm().text_color(t.soft).child(format!(
                "{} of {}",
                r.done.load(Relaxed),
                plan.items.len()
            )))
        } else {
            let done = r
                .outcomes
                .as_ref()
                .is_some_and(|v| self.dry || v.iter().any(|o| o.status != Status::WouldDo));
            let verb = match (self.dry, trash, gone) {
                (true, ..) => "Run the dry run".to_owned(),
                (_, _, 0) => format!("Move {} to Trash", count(trash, "item")),
                (_, 0, _) => format!("Delete {}", count(gone, "item")),
                _ => format!("Remove {}", count(trash + gone, "item")),
            };
            foot.child(
                self.button("export", "Save list…", Style2::Quiet, cx, |ui, _, cx| {
                    ui.export(cx)
                }),
            )
            .when(r.outcomes.is_none() && !plan.items.is_empty(), |d| {
                d.child(self.button(
                    "how",
                    if all_gone {
                        "Use the Trash instead"
                    } else {
                        "Delete permanently instead"
                    },
                    Style2::Quiet,
                    cx,
                    move |ui, _, cx| {
                        if let Some(Load::Ready(p)) = ui.review.as_mut().map(|r| &mut r.plan) {
                            p.set_action(if all_gone {
                                Action::Trash
                            } else {
                                Action::Delete
                            });
                        }
                        cx.notify();
                    },
                ))
            })
            .child(div().flex_1())
            .child(self.button(
                "close",
                if done { "Close" } else { "Cancel" },
                Style2::Plain,
                cx,
                |ui, w, cx| ui.close_review(w, cx),
            ))
            .when(!done && !plan.items.is_empty(), |d| {
                d.child(self.button(
                    "run",
                    verb,
                    if self.dry {
                        Style2::Plain
                    } else {
                        Style2::Main
                    },
                    cx,
                    |ui, w, cx| ui.confirm(w, cx),
                ))
            })
        };
        let note = (self.dry && r.outcomes.is_some()).then(|| {
            div().text_xs().text_color(t.soft).child(
                "To remove these for real, turn off Dry run in the sidebar and review again.",
            )
        });
        wrap(
            sheet
                .child(self.header(&title, sub))
                .child(list)
                .children(note)
                .child(foot),
        )
    }
}

fn said(o: &Outcome) -> &'static str {
    match (o.status, o.action) {
        (Status::WouldDo, Action::Trash) => "Would move to Trash",
        (Status::WouldDo, Action::Delete) => "Would delete",
        (Status::Done, Action::Trash) => "Moved to Trash",
        (Status::Done, Action::Delete) => "Deleted",
        (Status::Skipped, _) => "Skipped",
        (Status::Failed, _) => "Failed",
    }
}

impl Render for Ui {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.t();
        let page = match self.page {
            Page::Map => self.map_page(window, cx),
            Page::Smart => self.smart_page(cx),
            Page::Large => self.large_page(cx),
            Page::Dupes => self.dupes_page(cx),
            Page::Apps => self.apps_page(cx),
            Page::Startup => self.startup_page(cx),
            Page::Care => self.care_page(cx),
            Page::History => self.history_page(cx),
        };
        div()
            .id("root")
            .role(Role::Application)
            .aria_label("Alpona")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|ui, e, window, cx| ui.on_key(e, window, cx)))
            .on_action(cx.listener(|_, _: &NextStop, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &PrevStop, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|ui, _: &Look, window, _| ui.look(window)))
            .relative()
            .size_full()
            .flex()
            .bg(t.floor)
            .text_color(t.text)
            .child(self.sidebar(cx))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(div().h(px(14.)).flex_none())
                    .child(col().flex_1().min_h_0().child(page))
                    .child(self.collector(cx)),
            )
            .children(self.review.as_ref().map(|r| self.review_sheet(r, cx)))
    }
}
