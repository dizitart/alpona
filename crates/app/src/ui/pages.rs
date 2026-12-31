//! Drawing. No state changes here except through the methods of [`Ui`].
use super::{
    scene::{DISPLAY, Pose, Scene, alpha, ease, fade, glow},
    *,
};
use alpona_core::clean::Action;

#[derive(Clone, Copy)]
struct Theme {
    /// Opaque, for what floats above the scene.
    floor: Hsla,
    /// Glass: lets the scene through.
    panel: Hsla,
    line: Hsla,
    text: Hsla,
    soft: Hsla,
    hover: Hsla,
    good: Hsla,
    warn: Hsla,
}

fn theme(s: Scene) -> Theme {
    Theme {
        floor: s.deep().into(),
        panel: white().opacity(0.075),
        line: white().opacity(0.13),
        text: white(),
        // 4.5:1 or better for small text on the lightest part of every scene.
        soft: white().opacity(0.88),
        hover: white().opacity(0.12),
        good: rgb(0x9df5bd).into(),
        warn: rgb(0xffd98a).into(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style2 {
    Main,
    Plain,
    Quiet,
}

/// Lines of the history that are shown.
pub const PAST: usize = 500;

type Cx<'a> = Context<'a, Ui>;

/// A length at the normal text size. It grows with the text.
fn u(at_normal: f32) -> Rems {
    rems(at_normal / 16.)
}

fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}

/// The file name is what people look for, so long paths lose their middle.
fn short(p: &Path, home: &Path) -> String {
    let shown = match p.strip_prefix(home) {
        Ok(r) if !r.as_os_str().is_empty() => format!("~/{}", r.display()),
        _ => p.display().to_string(),
    };
    // Rules are written with "/", which Windows accepts but nobody there writes.
    if cfg!(windows) {
        shown.replace('/', "\\")
    } else {
        shown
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

struct Chip(String, Scene);
impl Render for Chip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = theme(self.1);
        div()
            .px_3()
            .py_1()
            .max_w(u(620.))
            .rounded(u(14.))
            .bg(t.floor)
            .border_1()
            .border_color(t.line)
            .shadow_lg()
            .text_color(t.text)
            .text_sm()
            .child(self.0.clone())
    }
}
struct Dragged(u32);

/// Says what a list leaves out.
fn more(all: usize, shown: usize, what: &str) -> Option<Div> {
    (all > shown).then(|| {
        div().p_3().text_xs().child(format!(
            "{} not shown here.",
            count((all - shown) as u64, what)
        ))
    })
}

impl Ui {
    /// Colours glide from the last page to this one.
    fn scene(&self) -> Scene {
        let k = if self.still {
            1.
        } else {
            ease(self.entered.elapsed().as_secs_f32() / 0.7)
        };
        scene::scene(self.from).to(scene::scene(self.page), k)
    }

    fn t(&self) -> Theme {
        theme(self.scene())
    }

    fn phase(&self) -> f32 {
        if self.still {
            0.
        } else {
            self.born.elapsed().as_secs_f32()
        }
    }

    fn pose(&self, busy: bool) -> Pose {
        let bloom = if self.still {
            1.
        } else {
            self.entered.elapsed().as_secs_f32() / 1.3
        };
        Pose {
            bloom: bloom.min(1.),
            phase: self.phase(),
            busy,
        }
    }

    /// Keeps a scene moving, gently, and only in the window in front.
    fn alive(&self, id: &'static str, busy: bool, d: Div) -> AnyElement {
        if self.still || !self.active {
            return d.into_any_element();
        }
        let tick = Animation::new(Duration::from_secs(60))
            .repeat()
            .with_max_fps(if busy { 60. } else { 30. });
        d.with_animation(id, tick, |d, _| d).into_any_element()
    }

    fn ornament(&self, size: f32, busy: bool) -> AnyElement {
        let (page, s, pose) = (self.page, self.scene(), self.pose(busy));
        let d = div()
            .relative()
            .flex_none()
            .size(u(size))
            .child(
                div()
                    .absolute()
                    .top(relative(0.2))
                    .left(relative(0.2))
                    .size(relative(0.6))
                    .rounded_full()
                    .shadow(vec![glow(alpha(s.b, 0.55), size * 0.22, 0.)]),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| scene::ornament(page, s, pose, b, window),
                )
                .absolute()
                .inset_0()
                .size_full(),
            );
        self.alive("ornament", busy, d)
    }

    /// The one big round button of a page.
    fn orb(
        &self,
        id: &'static str,
        label: &'static str,
        busy: bool,
        cx: &mut Cx,
        f: impl Fn(&mut Ui, &mut Window, &mut Cx) + 'static,
    ) -> AnyElement {
        let (s, pose) = (self.scene(), self.pose(busy));
        let ink = s.deep();
        div()
            .relative()
            .flex_none()
            .size(u(148.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| scene::halo(s, pose, b, window),
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .tab_stop(true)
                    .focusable()
                    .size(u(104.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(if busy {
                        fade(alpha(s.a, 0.25), alpha(s.b, 0.25), 160.)
                    } else {
                        fade(
                            scene::mix(s.a, rgb(0xffffff), 0.35),
                            scene::mix(s.a, s.b, 0.35),
                            165.,
                        )
                    })
                    .border_2()
                    .border_color(white().opacity(0.45))
                    .text_color(if busy { white() } else { ink.into() })
                    .font_family(DISPLAY)
                    .font_weight(FontWeight::BOLD)
                    .text_size(u(20.))
                    .shadow(vec![glow(alpha(s.a, 0.38), 26., 0.)])
                    .hover(move |d| {
                        d.border_color(white())
                            .shadow(vec![glow(alpha(s.a, 0.7), 44., 4.)])
                    })
                    .active(|d| d.opacity(0.8))
                    .focus_visible(|d| d.border_color(white()).border_4())
                    .on_click(cx.listener(move |ui, _, window, cx| f(ui, window, cx)))
                    .child(label),
            )
            .into_any_element()
    }

    /// Words on the left, the page's alpona on the right, the round button below.
    fn hero(
        &self,
        title: &str,
        sub: impl Into<SharedString>,
        busy: bool,
        extra: Option<AnyElement>,
        orb: Option<AnyElement>,
    ) -> AnyElement {
        let t = self.t();
        let (w, h) = (
            f32::from(self.room.width) / self.zoomed - 212.,
            f32::from(self.room.height) / self.zoomed,
        );
        let flower = (w * if w < 900. { 0.36 } else { 0.42 })
            .min(h * 0.52)
            .min(560.);
        let title_size = (w * 0.044).clamp(30., 52.);
        col()
            .flex_1()
            .min_h_0()
            .px_10()
            .pb_3()
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap_8()
                    .child(
                        col()
                            .id("words")
                            .flex_1()
                            .min_w_0()
                            .max_h_full()
                            .overflow_y_scroll()
                            .gap_4()
                            .child(
                                div()
                                    .id("title")
                                    .role(Role::Heading)
                                    .aria_label(title.to_owned())
                                    .font_family(DISPLAY)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(u(title_size))
                                    .line_height(u(title_size * 1.15))
                                    .child(title.to_owned()),
                            )
                            .child(
                                div()
                                    .text_size(u(16.))
                                    .line_height(u(25.))
                                    .text_color(t.soft)
                                    .max_w(u(440.))
                                    .child(sub.into()),
                            )
                            .children(extra),
                    )
                    .child(self.ornament(flower, busy)),
            )
            .child(row().justify_center().h(u(148.)).flex_none().children(orb))
            .into_any_element()
    }

    /// A number that counts up when it first appears.
    fn counted(&self, id: impl Into<ElementId>, bytes: u64, size: f32) -> impl IntoElement {
        div()
            .font_family(DISPLAY)
            .font_weight(FontWeight::BOLD)
            .text_size(u(size))
            .line_height(u(size * 1.15))
            .whitespace_nowrap()
            .with_animation(
                id,
                Animation::new(Duration::from_millis(900)).with_easing(ease_out_quint()),
                move |d, k| d.child(human((bytes as f64 * k as f64) as u64)),
            )
    }

    fn card(&self) -> Div {
        let t = self.t();
        col()
            .rounded(u(16.))
            .border_1()
            .border_color(t.line)
            .bg(fade(white().opacity(0.11), white().opacity(0.055), 170.))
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
            .px(u(14.))
            .py(u(5.))
            .rounded_full()
            .text_sm()
            .whitespace_nowrap()
            .cursor_pointer()
            .border_1()
            .focus_visible(move |s| s.border_color(t.text))
            .on_click(cx.listener(move |ui, _, window, cx| f(ui, window, cx)))
            .child(label);
        match look {
            Style2::Main => b
                .bg(white())
                .border_color(white())
                .text_color(t.floor)
                .font_weight(FontWeight::SEMIBOLD)
                // A white border would not show on white.
                .focus_visible(move |s| s.shadow(vec![glow(t.warn, 0., 3.)]))
                .hover(|s| s.shadow(vec![glow(white().opacity(0.45), 14., 0.)])),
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
            .size(u(18.))
            .rounded(u(6.))
            .border_1()
            .border_color(if full { t.text } else { t.soft })
            .when(full, |d| d.bg(t.text))
            .text_color(t.floor)
            .text_size(u(12.))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .focus_visible(move |s| {
                if full {
                    s.shadow(vec![glow(t.warn, 0., 3.)])
                } else {
                    s.border_2().border_color(t.warn)
                }
            })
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
                    .text_size(u(30.))
                    .line_height(u(38.))
                    .font_family(DISPLAY)
                    .font_weight(FontWeight::BOLD)
                    .child(title.to_owned()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(t.soft)
                    .max_w(u(640.))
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
            .w(u(64.))
            .py(u(2.))
            .rounded_full()
            .bg(c.opacity(0.16))
            .text_center()
            .text_xs()
            .text_color(c)
            .child(name)
    }

    fn sized(&self, bytes: u64) -> Div {
        div()
            .flex_none()
            .w(u(72.))
            .text_right()
            .text_sm()
            .child(human(bytes))
    }

    /// A path that loses its middle when it must, and is whole under the pointer.
    fn path_line(&self, id: impl Into<ElementId>, path: String) -> Stateful<Div> {
        let (whole, scene) = (path.clone(), self.scene());
        div()
            .id(id)
            .min_w_0()
            .text_ellipsis_middle()
            .tooltip(move |_, cx| cx.new(|_| Chip(whole.clone(), scene)).into())
            .child(path)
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
        let show = format!("Show {path}");
        let id: ElementId = id.into();
        // Beside the list of apps there is no room for both on one line.
        let tall = self.page == Page::Apps;
        let note = note.map(|n| div().flex_none().text_xs().text_color(t.soft).child(n));
        let (under, beside) = if tall { (note, None) } else { (None, note) };
        row()
            .w_full()
            .min_w_0()
            .flex_none()
            .gap_3()
            .h(u(if tall { 46. } else { 32. }))
            .px_3()
            .rounded(u(10.))
            .hover(move |s| s.bg(t.hover))
            .child(if locked {
                div().size(u(18.)).flex_none().into_any_element()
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
                col()
                    .flex_1()
                    .min_w_0()
                    .child(self.path_line((id.clone(), "path"), path).text_sm())
                    .children(under),
            )
            .children(beside)
            .child(
                self.button((id, "show"), "Show", Style2::Quiet, cx, move |_, _, cx| {
                    cx.reveal_path(&p)
                })
                .aria_label(show),
            )
            .child(self.sized(size))
    }

    // ------------------------------------------------------------ frame

    /// A strip to drag the window by, with the three window buttons.
    fn frame(&self, cx: &mut Cx) -> impl IntoElement {
        row()
            .h(u(44.))
            .flex_none()
            .px_3()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |e, window, _| {
                        if e.click_count == 2 {
                            window.zoom_window()
                        } else {
                            window.start_window_move()
                        }
                    }),
            )
            .child(
                self.button("minimise", "–", Style2::Quiet, cx, |_, window, _| {
                    window.minimize_window()
                })
                .aria_label("Minimise"),
            )
            .child(
                self.button("maximise", "□", Style2::Quiet, cx, |_, window, _| {
                    window.zoom_window()
                })
                .aria_label("Maximise"),
            )
            .child(
                self.button("close", "✕", Style2::Quiet, cx, |_, window, _| {
                    window.remove_window()
                })
                .aria_label("Close"),
            )
    }

    fn sidebar(&self, cx: &mut Cx) -> impl IntoElement {
        let (t, s) = (self.t(), self.scene());
        const STEP: f32 = 42.;
        let at = PAGES.iter().position(|p| p.0 == self.page).unwrap_or(0);
        col()
            .w(u(212.))
            .flex_none()
            .pt(u(60.))
            .pb_4()
            .px_3()
            .bg(black().opacity(0.16))
            .border_r_1()
            .border_color(white().opacity(0.07))
            .child(
                col()
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .h(u(STEP - 4.))
                            .rounded(u(12.))
                            .bg(fade(white().opacity(0.24), white().opacity(0.10), 100.))
                            .border_1()
                            .border_color(white().opacity(0.16))
                            .with_spring(
                                "here",
                                SpringAnimation::new(SpringConfig::new(420., 32., 1.))
                                    .to(px(at as f32 * STEP * self.zoomed))
                                    .with_epsilon(0.25),
                                |d, y| d.top(y),
                            ),
                    )
                    .children(PAGES.iter().enumerate().map(|(i, &(p, name))| {
                        let on = self.page == p;
                        let ink = if on {
                            scene::mix(s.a, rgb(0xffffff), 0.3).into()
                        } else {
                            t.soft
                        };
                        row()
                            .id(("page", i))
                            .role(Role::Tab)
                            .aria_label(name)
                            .aria_selected(on)
                            .tab_stop(true)
                            .focusable()
                            .relative()
                            .h(u(STEP - 4.))
                            .mb(u(4.))
                            .px_3()
                            .gap_3()
                            .rounded(u(12.))
                            .border_1()
                            .border_color(transparent_black())
                            .focus_visible(move |s| s.border_color(t.text))
                            .text_sm()
                            .cursor_pointer()
                            .text_color(if on { t.text } else { t.soft })
                            .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .when(!on, |d| {
                                d.hover(|s| s.bg(white().opacity(0.06)).text_color(white()))
                            })
                            .on_click(cx.listener(move |ui, _, window, cx| {
                                ui.show(p, cx);
                                window.focus(&ui.focus, cx);
                            }))
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    move |b, _, window, _| scene::icon(p, b, ink, window),
                                )
                                .size(u(18.))
                                .flex_none(),
                            )
                            .child(name)
                    })),
            )
            .child(div().flex_1())
            .children(self.news_card(cx))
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
                    .rounded(u(14.))
                    .bg(t.panel)
                    .border_1()
                    .border_color(if self.dry {
                        t.good.opacity(0.55)
                    } else {
                        t.line
                    })
                    .focus_visible(move |s| s.border_color(t.text))
                    .cursor_pointer()
                    .on_click(cx.listener(|ui, _, _, cx| ui.set_dry(!ui.dry, cx)))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(u(36.))
                            .h(u(21.))
                            .rounded_full()
                            .bg(if self.dry {
                                t.good
                            } else {
                                white().opacity(0.25)
                            })
                            .child(
                                div()
                                    .absolute()
                                    .top(u(2.))
                                    .size(u(17.))
                                    .rounded_full()
                                    .bg(if self.dry { t.floor } else { white() })
                                    .with_spring(
                                        "knob",
                                        SpringAnimation::new(SpringConfig::new(520., 30., 1.))
                                            .to(px(if self.dry { 17. } else { 2. } * self.zoomed))
                                            .with_epsilon(0.1),
                                        |d, x| d.left(x),
                                    ),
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
        let (t, s) = (self.t(), self.scene());
        let n = self.picked.len() as u64;
        row()
            .id("collector")
            .flex_none()
            .min_h(u(54.))
            .py_2()
            .mx_5()
            .mb_4()
            .pl_5()
            .pr_3()
            .gap_3()
            .rounded(u(18.))
            .border_1()
            .border_color(t.line)
            .bg(if n > 0 {
                fade(alpha(s.b, 0.42), alpha(s.a, 0.26), 90.)
            } else {
                t.panel.into()
            })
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
        let s = self.scene();
        let folder = self.button(
            "folder",
            "Scan a folder…",
            Style2::Quiet,
            cx,
            |_, _, cx| {
                let ask = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some("Scan".into()),
                });
                cx.spawn(async move |ui, cx| {
                    if let Ok(Ok(Some(p))) = ask.await {
                        let path = p[0].clone();
                        let name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        // No capacity: "hidden space" has no meaning for one folder.
                        ui.update(cx, |ui, cx| {
                            ui.scan_volume(
                                Volume {
                                    path,
                                    name,
                                    total: 0,
                                    free: 0,
                                },
                                cx,
                            )
                        })
                        .ok();
                    }
                })
                .detach();
            },
        );
        let extra = col()
            .gap_3()
            .max_w(u(480.))
            .child(col().id("disks").gap_2().max_h(u(230.)).overflow_y_scroll().children(self.volumes.iter().enumerate().map(|(i, v)| {
                let (used, v2) = (v.total - v.free, v.clone());
                let share = used as f32 / v.total.max(1) as f32;
                let bar = if share > 0.9 { fade(rgb(0xff8a5c), rgb(0xff4f6d), 90.) } else { fade(s.b, s.a, 90.) };
                self.card().flex_none().flex_row().items_center().gap_4().p_4()
                    .child(
                        col().flex_1().min_w_0().gap_2()
                            .child(row().justify_between().gap_3().child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(v.name.clone())).child(div().flex_none().text_xs().text_color(t.soft).child(format!("{} free of {}", human(v.free), human(v.total)))))
                            .child(div().h(u(8.)).w_full().rounded_full().bg(black().opacity(0.25)).child(
                                div().h_full().rounded_full().bg(bar).with_animation(("fill", i), Animation::new(Duration::from_millis(1100)).with_easing(ease_out_quint()), move |d, k| d.w(relative(share * k))),
                            )),
                    )
                    .when(i > 0, |d| d.child(self.button(("scan", i), "Scan", Style2::Plain, cx, move |ui, _, cx| ui.scan_volume(v2.clone(), cx))))
            })))
            .child(row().child(folder))
            .when(!self.access, |d| {
                d.child(
                    row().gap_3().p_3().pl_4().rounded(u(16.)).bg(t.warn.opacity(0.12)).border_1().border_color(t.warn.opacity(0.4))
                        .child(col().flex_1().min_w_0().child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Some folders are hidden")).child(div().text_xs().text_color(t.soft).child("macOS hides Mail, Safari, the Trash and more. In Full Disk Access, press + and add Alpona.")))
                        .child(self.button("access", "Open settings", Style2::Plain, cx, |_, _, cx| cx.open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles"))),
                )
            })
            .into_any_element();
        let orb = self.volumes.first().cloned().map(|v| {
            self.orb("scan-main", "Scan", false, cx, move |ui, _, cx| {
                ui.scan_volume(v.clone(), cx)
            })
        });
        self.hero(
            "Where did it all go?",
            "Scan reads your startup disk and draws it as a map. It changes nothing.",
            false,
            Some(extra),
            orb,
        )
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
        if self.hover != self.hover_seen {
            (self.hover_seen, self.hover_at) = (self.hover, Instant::now());
        }
        let since = |t: Instant, secs: f32| {
            if self.still {
                1.
            } else {
                (t.elapsed().as_secs_f32() / secs).min(1.)
            }
        };
        let (lift, bloom) = (since(self.hover_at, 0.16), since(self.started, 1.4));
        if zoom.is_some() || lift < 1. || bloom < 1. || (scanning && !self.still) {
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
            lift: ease(lift),
            bloom,
        };
        let s = self.scene();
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
        // Radius of the hole; a guess until the first frame has measured the map.
        let inner = map::hole(self.map_bounds.get()).unwrap_or(68.);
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
            .min_w(u(320.))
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
                        ui.open_menu(e.position, n, cx);
                    }
                }),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(u(240.)).rounded_full().shadow(vec![glow(
                        alpha(s.b, 0.5),
                        120.,
                        0.,
                    )])),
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
                            .w(px(inner * 1.64))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(inner * 0.35))
                                    .line_height(px(inner * 0.44))
                                    .font_family(DISPLAY)
                                    .font_weight(FontWeight::BOLD)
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
        } else if self.stopped() {
            format!("Stopped early: {}", count(scan.files.load(Relaxed), "file"))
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
            .h(u(34.))
            .px_4()
            .rounded_full()
            .border_1()
            .border_color(if typing { t.text } else { t.line })
            .bg(t.panel)
            .text_sm()
            .cursor_text()
            .key_context("Search")
            .overflow_hidden()
            .on_action(cx.listener(|ui, _: &Cut, _, cx| ui.copy(true, cx)))
            .on_action(cx.listener(|ui, _: &Copy, _, cx| ui.copy(false, cx)))
            .on_action(cx.listener(|ui, _: &Paste, _, cx| ui.paste_text(cx)))
            .on_action(cx.listener(|ui, _: &SelectAll, _, cx| ui.select_all(cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|ui, e: &MouseDownEvent, window, cx| {
                    window.focus(&ui.search_focus, cx);
                    if e.click_count > 1 {
                        ui.select_all(cx);
                    } else {
                        ui.point_at(e.position, e.modifiers.shift, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|ui, e: &MouseMoveEvent, window, cx| {
                if e.pressed_button == Some(MouseButton::Left) && ui.search_focus.is_focused(window)
                {
                    ui.point_at(e.position, true, cx);
                }
            }))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .when(self.query.is_empty() && !typing, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .text_color(t.soft)
                                .child("Search by name"),
                        )
                    })
                    .child(self.search_text(alpha(self.scene().b, 0.8), cx)),
            );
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
                            .child(
                                self.button("disks", "Disks", Style2::Quiet, cx, |ui, _, cx| {
                                    ui.stop_scan();
                                    ui.scan = None;
                                    ui.volumes = system::volumes();
                                    cx.notify();
                                }),
                            )
                            .children(crumbs.into_iter().skip(skip).map(|(id, name)| {
                                row()
                                    .min_w_0()
                                    .child(div().text_color(t.soft).child("›"))
                                    .child(
                                        self.button(
                                            ("crumb", id),
                                            name,
                                            Style2::Quiet,
                                            cx,
                                            move |ui, _, cx| ui.go(id, cx),
                                        )
                                        .min_w_0()
                                        .flex_shrink_1()
                                        .truncate(),
                                    )
                            })),
                    )
                    .child(map),
            )
            .child(
                col()
                    .w(u(372.))
                    .flex_none()
                    .min_h_0()
                    .pt_5()
                    .pr_4()
                    .pb_3()
                    .gap_2()
                    .child(search)
                    .child(if self.rows.is_empty() && !self.query.is_empty() {
                        self.empty("Nothing has that name.").into_any_element()
                    } else {
                        list.into_any_element()
                    })
                    .when(small.0 > 0 && self.query.is_empty(), |d| {
                        d.child(
                            row()
                                .px_3()
                                .py_1()
                                .text_sm()
                                .text_color(t.soft)
                                .child(
                                    div().flex_1().child(format!(
                                        "{} under 1 MB",
                                        count(small.1 as u64, "file")
                                    )),
                                )
                                .child(self.sized(small.0)),
                        )
                    })
                    .when(hidden > 0, |d| {
                        d.child(
                            col()
                                .p_4()
                                .gap_1()
                                .rounded(u(16.))
                                .bg(t.panel)
                                .border_1()
                                .border_color(t.line)
                                .child(
                                    row()
                                        .justify_between()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("Hidden space")
                                        .child(human(hidden)),
                                )
                                .child(div().text_xs().text_color(t.soft).child(format!(
                                    "Used, but in no folder Alpona could read: {}{}{}.",
                                    if MAC {
                                        "system volumes, swap, search indexes"
                                    } else {
                                        "file system records, snapshots, reserved space"
                                    },
                                    match self.space.get().map_or(0, |s| s.snapshots.len()) {
                                        0 => String::new(),
                                        n => format!(
                                            ", {}",
                                            count(n as u64, "Time Machine snapshot")
                                        ),
                                    },
                                    if locked > 0 {
                                        format!(", {}", count(locked as u64, "locked folder"))
                                    } else {
                                        String::new()
                                    }
                                )))
                                .child(
                                    row()
                                        .when(locked > 0, |d| {
                                            d.child(self.button(
                                                "locked",
                                                "Measure locked folders…",
                                                Style2::Quiet,
                                                cx,
                                                |ui, _, cx| ui.measure_locked(cx),
                                            ))
                                        })
                                        .when(cfg!(target_os = "macos"), |d| {
                                            d.child(self.button(
                                                "space",
                                                "Look inside…",
                                                Style2::Quiet,
                                                cx,
                                                |ui, _, cx| ui.show(Page::Care, cx),
                                            ))
                                        }),
                                ),
                        )
                    })
                    .child(
                        row()
                            .justify_between()
                            .px_3()
                            .text_xs()
                            .text_color(t.soft)
                            .child(status)
                            .child(if scanning {
                                self.button("stop", "Stop", Style2::Quiet, cx, |ui, _, _| {
                                    ui.stop_scan()
                                })
                            } else {
                                self.button(
                                    "again",
                                    "Scan again",
                                    Style2::Quiet,
                                    cx,
                                    |ui, _, cx| {
                                        if let Some(v) = ui.scanned.clone() {
                                            ui.scan_volume(v, cx);
                                        }
                                    },
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    fn item_menu(&self, cx: &mut Cx) -> Option<impl IntoElement> {
        let (at, id, marked) = self.menu?;
        let t = self.t();
        let lines = self.menu_items(id).into_iter().enumerate();
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        col()
                            .id("menu")
                            .role(Role::Menu)
                            .aria_label("Item")
                            .occlude()
                            .min_w(u(180.))
                            .p_1()
                            .rounded(u(12.))
                            .bg(t.floor)
                            .border_1()
                            .border_color(t.line)
                            .shadow_lg()
                            .text_sm()
                            .on_mouse_down_out(cx.listener(|ui, _, _, cx| {
                                ui.menu = None;
                                cx.notify();
                            }))
                            .children(lines.map(|(i, (name, _))| {
                                div()
                                    .id(("menu", i))
                                    .role(Role::MenuItem)
                                    .aria_label(name)
                                    .px_3()
                                    .py(u(6.))
                                    .rounded(u(8.))
                                    .cursor_pointer()
                                    .when(i == marked, |d| d.bg(t.hover))
                                    .on_mouse_move(cx.listener(move |ui, _, _, cx| {
                                        if let Some(m) = ui.menu.as_mut().filter(|m| m.2 != i) {
                                            m.2 = i;
                                            cx.notify();
                                        }
                                    }))
                                    .on_click(cx.listener(move |ui, _, window, cx| {
                                        ui.menu_pick(i, window, cx)
                                    }))
                                    .child(name)
                            })),
                    ),
            )
            .priority(1),
        )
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
                    .map_or(map::grey(), |a| a.color);
                let label = format!("{name}, {}", human(n.size));
                let (drag, scene) = (name.clone(), self.scene());
                Some(
                    row()
                        .id(("row", id))
                        .role(Role::ListItem)
                        .aria_label(label.clone())
                        .h(u(38.))
                        .w_full()
                        .px_3()
                        .gap_3()
                        .rounded(u(10.))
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
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |ui, e: &MouseDownEvent, window, cx| {
                                window.focus(&ui.focus, cx);
                                ui.open_menu(e.position, id, cx);
                            }),
                        )
                        .on_drag(Dragged(id), move |_, _, _, cx| {
                            cx.new(|_| Chip(drag.clone(), scene))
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
                                .gap(u(3.))
                                .child(div().text_sm().truncate().child(if dir {
                                    format!("{name}  ›")
                                } else {
                                    name
                                }))
                                .child(
                                    div()
                                        .h(u(3.))
                                        .rounded_full()
                                        .bg(fade(
                                            color,
                                            Hsla {
                                                l: (color.l + 0.12).min(0.92),
                                                ..color
                                            },
                                            90.,
                                        ))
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
                let orb = self.orb("go", "Scan", false, cx, |ui, _, cx| ui.smart_scan(cx));
                return self.hero(&format!("Sweep your {COMPUTER} clean"), "Smart Scan finds caches, logs, old installers and build leftovers. You see every item before anything happens.", false, None, Some(orb));
            }
            Load::Busy => {
                return self.hero(
                    "Sweeping your files",
                    "Looking for items that are safe to remove…",
                    true,
                    None,
                    None,
                );
            }
            Load::Ready(f) => f,
        };
        let total: u64 = found.iter().map(Found::size).sum();
        let sub = format!(
            "found. Items marked Safe are rebuilt by their apps, so they are ticked already.{}",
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
        let sum = |g: &str| {
            found
                .iter()
                .filter(|f| f.rule.group == g)
                .map(Found::size)
                .sum::<u64>()
        };
        groups.sort_by_key(|g| std::cmp::Reverse(sum(g)));
        let parts: Vec<(&str, u64, Hsla)> = groups
            .into_iter()
            .enumerate()
            .map(|(i, g)| (g, sum(g), map::pigment(i)))
            .collect();
        page.child(
            row()
                .gap_6()
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .id("title")
                                .role(Role::Heading)
                                .aria_label(format!("Smart Scan, {} found", human(total)))
                                .child(self.counted("found", total, 60.)),
                        )
                        .child(div().text_sm().text_color(t.soft).max_w(u(460.)).child(sub)),
                )
                .child(self.ornament(150., false))
                .child(
                    self.button("again", "Scan again", Style2::Plain, cx, |ui, _, cx| {
                        ui.smart_scan(cx)
                    })
                    .self_start(),
                ),
        )
        // One bar, a slice per group; the same colours mark the groups below.
        .child(row().flex_none().h(u(14.)).w_full().gap(u(3.)).children(
            parts.iter().enumerate().map(|(i, &(_, n, c))| {
                let share = (n as f32 / total.max(1) as f32).max(0.008);
                div()
                    .h_full()
                    .rounded_full()
                    .bg(fade(
                        c,
                        Hsla {
                            l: (c.l + 0.1).min(0.9),
                            ..c
                        },
                        90.,
                    ))
                    .with_animation(
                        ("slice", i),
                        Animation::new(Duration::from_millis(900)).with_easing(ease_out_quint()),
                        move |mut d, k| {
                            d.style().flex_grow = Some(share * k);
                            d
                        },
                    )
            }),
        ))
        .children(parts.into_iter().map(|(g, n, c)| {
            let mut rules: Vec<_> = found.iter().filter(|f| f.rule.group == g).collect();
            rules.sort_by_key(|f| std::cmp::Reverse(f.size()));
            col()
                .flex_none()
                .gap_2()
                .child(
                    row()
                        .gap_2()
                        .px_1()
                        .child(div().size(u(10.)).rounded_full().bg(c))
                        .child(
                            div()
                                .flex_1()
                                .font_family(DISPLAY)
                                .font_weight(FontWeight::BOLD)
                                .child(g.to_owned()),
                        )
                        .child(div().pr_3().text_sm().text_color(t.soft).child(human(n))),
                )
                .child(
                    self.card()
                        .children(rules.into_iter().map(|f| self.rule_card(f, cx))),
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
                        div().size(u(18.)).flex_none().into_any_element()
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
                d.child(col().pb_2().pl_6().children(shown).children(more(
                    f.hits.len(),
                    200,
                    "smaller item",
                )))
            })
    }

    fn large_page(&self, cx: &mut Cx) -> AnyElement {
        let page = self.page("large").child(self.header("Large and old files", "Your biggest files, by when you last opened or changed them. System files and parts of apps are left out."));
        if !self.scan.as_ref().is_some_and(|s| s.done.load(Relaxed)) {
            return self.need_scan(
                "Find the heavy ones",
                "Lists your biggest files, by when you last opened or changed them.",
                cx,
            );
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
                .flex_wrap()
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
                    "{}{}, {}",
                    if self.stopped() {
                        "Scan stopped early: "
                    } else {
                        ""
                    },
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

    fn need_scan(&self, title: &str, sub: &str, cx: &mut Cx) -> AnyElement {
        if self.scanning() {
            return self.hero(
                title,
                "Waiting for the disk scan to finish…",
                true,
                None,
                None,
            );
        }
        let orb = self.orb("scan-first", "Scan", false, cx, |ui, _, cx| {
            if let Some(v) = ui.volumes.first().cloned() {
                ui.scan_volume(v, cx);
                ui.show(Page::Map, cx);
            }
        });
        self.hero(
            title,
            format!("{sub} It uses the disk map, so scan the startup disk first."),
            false,
            None,
            Some(orb),
        )
    }

    fn dupes_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let page = self.page("dupes").overflow_y_scroll();
        let head = self.header("Duplicates", "Files of 1 MB or more in your home folder with exactly the same content. Alpona always keeps at least one copy.");
        if !self.scan.as_ref().is_some_and(|s| s.done.load(Relaxed)) {
            return self.need_scan(
                "Seeing double?",
                "Finds files with exactly the same content and always keeps one copy.",
                cx,
            );
        }
        let groups = match &self.dupes {
            Load::None => {
                let orb = self.orb("find", "Find", false, cx, |ui, _, cx| ui.find_dupes(cx));
                return self.hero("Seeing double?", "Finds files of 1 MB or more in your home folder with exactly the same content. Alpona always keeps at least one copy.", false, None, Some(orb));
            }
            Load::Busy => {
                let orb = self.orb("stop", "Stop", true, cx, |ui, _, _| {
                    ui.dupes_stop.store(true, Relaxed)
                });
                return self.hero(
                    "Comparing files",
                    format!("{} read so far.", human(self.dupes_read.load(Relaxed))),
                    true,
                    None,
                    Some(orb),
                );
            }
            Load::Ready(g) => g,
        };
        let early = self.stopped() || self.dupes_stop.load(Relaxed);
        let extra: u64 = groups
            .iter()
            .map(|g| g.size * (g.files.len() as u64 - 1))
            .sum();
        page.child(head)
            .child(
                row()
                    .gap_2()
                    .child(div().flex_1().text_sm().text_color(t.soft).child(format!("{}, {} in extra copies. Copies that share storage may free less; the review shows the real figure.{}", count(groups.len() as u64, "group"), human(extra), if early { " Stopped early, so there may be more." } else { "" })))
                    .child(self.button("keep-oldest", "Tick all but the oldest", Style2::Plain, cx, |ui, _, cx| {
                        let Load::Ready(g) = &ui.dupes else { return };
                        let picks = g.iter().flat_map(|g| g.files[1..].iter().map(|f| (Pick { reason: "Duplicate".into(), ..Pick::chosen(f) }, g.size))).collect();
                        ui.set_all(picks, true, cx);
                    }))
                    .child(self.button("again", "Find again", Style2::Quiet, cx, |ui, _, cx| ui.find_dupes(cx))),
            )
            .when(groups.is_empty(), |d| d.child(self.empty(if early { "None found before it was stopped." } else { "No duplicates found." })))
            // ponytail: draws the 200 largest groups; use a virtual list if people need more at once.
            .children(groups.iter().take(200).enumerate().map(|(g, group)| {
                col()
                    .p_2()
                    .rounded(u(16.))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .child(div().px_3().py_1().text_xs().text_color(t.soft).child(format!("{} copies of {}", group.files.len(), human(group.size))))
                    .children(group.files.iter().enumerate().map(|(i, f)| {
                        let pick = Pick { reason: "Duplicate".into(), ..Pick::chosen(f) };
                        self.pick_row((ElementId::Name(format!("dupe-{g}").into()), i.to_string()), pick, group.size, (i == 0).then(|| "oldest".into()), false, cx)
                    }))
            }))
            .children(more(groups.len(), 200, "smaller group"))
            .into_any_element()
    }

    fn apps_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let page = self.page("apps").child(self.header("Apps", if MAC { "Remove an app together with the files it left around your Mac. Untick the app itself to reset it instead. Apple’s own apps are not listed." } else { "Uninstall an app the way your system does it, then clear everything it left behind." }));
        let Load::Ready(all) = &self.apps else {
            return page
                .child(self.empty("Reading your apps…"))
                .into_any_element();
        };
        let ink = self.scene();
        let line = |on: bool, id: usize| {
            row()
                .id(("app", id))
                .role(Role::ListItem)
                .tab_stop(true)
                .focusable()
                .flex_none()
                .gap_3()
                .h(u(52.))
                .px_3()
                .rounded(u(10.))
                .cursor_pointer()
                .border_1()
                .border_color(transparent_black())
                .focus_visible(move |s| s.border_color(t.text))
                .when(on, |d| d.bg(t.hover))
                .hover(move |s| s.bg(t.hover))
        };
        let left = col()
            .id("app-list")
            .w(u(if self.room.width < px(1100.) * self.zoomed {
                264.
            } else {
                300.
            }))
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
                    .child(match self.icons.get(i).cloned().flatten() {
                        Some(pic) => img(pic).size(u(34.)).flex_none().into_any_element(),
                        None => div()
                            .size(u(30.))
                            .mx(u(2.))
                            .flex_none()
                            .rounded(u(8.))
                            .bg(fade(ink.a, ink.b, 160.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(t.floor)
                            .font_weight(FontWeight::BOLD)
                            .child(a.name.chars().next().unwrap_or(' ').to_string())
                            .into_any_element(),
                    })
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
                    // Windows does not know the size of every app.
                    .children((a.size > 0).then(|| self.sized(a.size)))
            }));
        let right = col()
            .id("app-parts")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .gap_1()
            .rounded(u(16.))
            .bg(t.panel)
            .border_1()
            .border_color(t.line);
        let right = match &self.parts {
            Load::None => right.child(self.empty("Choose an app to see its files.")),
            Load::Busy => right.child(self.empty("Looking for its files…")),
            Load::Ready(v) => {
                let trusted: Vec<_> = v
                    .iter()
                    .filter(|p| p.0.level == Level::Safe)
                    .cloned()
                    .collect();
                let on = trusted.iter().all(|p| self.picked.contains_key(&p.0.path));
                let every = v.clone();
                let all_on = every.iter().all(|p| self.picked.contains_key(&p.0.path));
                let headline = match &self.gone {
                    Some(a) if v.is_empty() => {
                        Some(format!("{} is gone and left nothing behind.", a.name))
                    }
                    Some(a) => Some(format!("{} is gone. It left this behind:", a.name)),
                    None if self.app.is_none() => Some(
                        "These seem to belong to apps that are gone. Look before you tick.".into(),
                    ),
                    None => None,
                };
                let remover = self
                    .app
                    .filter(|&i| all.get(i).is_some_and(|a| a.remover.is_some()));
                right
                        .children(headline.map(|h| div().p_2().text_sm().child(h)))
                        .when_some(remover, |d, i| {
                            let busy = matches!(self.task, Some((REMOVE, Load::Busy)));
                            d.child(
                                row()
                                    .p_2()
                                    .gap_4()
                                    .child(col().flex_1().min_w_0().child(div().text_sm().text_color(t.soft).child("Uninstall it first. Then Alpona shows everything it left, ready to remove.")).children(self.said_by(REMOVE)))
                                    .when(!busy, |d| d.child(self.button("uninstall", "Uninstall…", Style2::Main, cx, move |ui, window, cx| ui.remove_app(i, window, cx)))),
                            )
                        })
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
                                .gap_4()
                                .child(div().flex_1().min_w_0().text_sm().text_color(t.soft).child(
                                    if self.gone.is_some() || !MAC { "Data that surely belongs to this app." } else { "Ticking all takes the app and the data that carries its ID." },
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
                        .when(every.iter().any(|p| p.0.level != Level::Safe) && !self.app_busy, |d| {
                            d.child(
                                row()
                                    .p_2()
                                    .gap_4()
                                    .child(div().flex_1().min_w_0().text_sm().text_color(t.soft).child("Including matches by name. Check those first."))
                                    .child(self.button("everything", if all_on { "Untick everything" } else { "Tick everything" }, Style2::Plain, cx, move |ui, _, cx| ui.set_all(every.clone(), !all_on, cx))),
                            )
                        })
                        .when(v.is_empty() && self.gone.is_none(), |d| d.child(self.empty("Nothing found.")))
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
            .child(row().gap_4().justify_between().items_start().child(self.header("Startup items", format!("Background programs that start by themselves. Turning one off takes effect at the next login, and you can turn it on again here.{}", if MAC { " Change items for all users in Login Items settings." } else if WINDOWS { " Change items for all users in Startup settings." } else { "" })).flex_1().min_w_0()).when(!cfg!(target_os = "linux"), |d| d.child(
                self.button("login", if MAC { "Login Items settings" } else { "Startup settings" }, Style2::Plain, cx, |_, _, cx| cx.open_url(if MAC { "x-apple.systempreferences:com.apple.LoginItems-Settings.extension" } else { "ms-settings:startupapps" })),
            )));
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
                .rounded(u(16.))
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
                                    row()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .truncate()
                                                .child(s.name().to_owned()),
                                        )
                                        .when(s.name() != s.label, |d| {
                                            d.child(
                                                self.path_line(("label", i), s.label.clone())
                                                    .flex_1()
                                                    .text_xs()
                                                    .text_color(t.soft),
                                            )
                                        }),
                                )
                                .child(
                                    self.path_line(("program", i), s.program.clone())
                                        .text_xs()
                                        .text_color(t.soft),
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
                            d.child(
                                self.button(
                                    ("startup", i),
                                    if s.enabled { "Turn off" } else { "Turn on" },
                                    Style2::Plain,
                                    cx,
                                    move |ui, _, cx| ui.switch_startup(i, cx),
                                )
                                .aria_label(format!(
                                    "Turn {} {}",
                                    if s.enabled { "off" } else { "on" },
                                    s.name()
                                )),
                            )
                        })
                })),
        )
        .into_any_element()
    }

    fn care_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        self.page("care")
            .overflow_y_scroll()
            .child(self.header("Maintenance", "Tools that come with your system or with apps you installed. Run one when you have the problem it describes; none of them need running regularly."))
            .when(cfg!(target_os = "macos"), |d| d.child(self.space_card(cx)))
            .child(self.version_card(cx))
            .child(self.size_card(cx))
            .child(col().gap_3().children(system::tasks().into_iter().enumerate().map(|(i, task)| {
                let busy = self.task.as_ref().is_some_and(|x| x.0 == task.name && matches!(x.1, Load::Busy));
                col()
                    .gap_2()
                    .p_4()
                    .rounded(u(16.))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .child(
                        row()
                            .gap_4()
                            .child(col().flex_1().min_w_0().child(div().text_sm().font_weight(FontWeight::MEDIUM).child(task.name)).child(div().text_xs().text_color(t.soft).child(format!("{}{}", task.why, if task.admin { " Asks for an administrator password." } else { "" }))))
                            .when(!busy, |d| {
                                d.child(self.button(("task", i), "Run", Style2::Plain, cx, move |ui, _, cx| {
                                    if let Some(task) = system::tasks().into_iter().nth(i) {
                                        ui.run_task(task, cx);
                                    }
                                }))
                            }),
                    )
                    .children(self.said_by(task.name))
            })))
            .into_any_element()
    }

    /// The words and the button for where an update stands.
    fn news(&self, id: &'static str, cx: &mut Cx) -> (String, Option<Stateful<Div>>) {
        let act = |label: &str, cx: &mut Cx, f: fn(&mut Ui, &mut Cx)| {
            let label = label.to_owned();
            Some(self.button(id, label, Style2::Main, cx, move |ui, _, cx| f(ui, cx)))
        };
        let look: fn(&mut Ui, &mut Cx) = |ui, cx| ui.look_for_update(true, cx);
        match &self.news {
            _ if self.kind == update::Kind::Store => {
                ("The Microsoft Store updates Alpona.".into(), None)
            }
            News::None => (String::new(), act("Look now", cx, look)),
            News::Looking => ("Looking…".into(), None),
            News::Newest => (
                "This is the newest version.".into(),
                act("Look again", cx, look),
            ),
            News::Found(u) => match &u.file {
                Some(f) => (
                    format!("Alpona {} is available, {}.", u.version, human(f.2)),
                    act("Update", cx, |ui, cx| ui.update_now(cx)),
                ),
                None => (
                    format!(
                        "Alpona {} is available. This copy cannot replace itself.",
                        u.version
                    ),
                    act("Get it", cx, |ui, cx| ui.update_now(cx)),
                ),
            },
            News::Working(u) => (format!("Getting Alpona {}…", u.version), None),
            News::Ready(v) => (
                format!("Alpona {v} is ready."),
                act("Restart", cx, |ui, cx| ui.restart(cx)),
            ),
            News::Failed(why) => (why.clone(), act("Try again", cx, look)),
        }
    }

    fn version_card(&self, cx: &mut Cx) -> Div {
        let t = self.t();
        let (text, act) = self.news("version", cx);
        let on = self.look;
        self.card()
            .p_4()
            .gap_3()
            .child(
                row()
                    .gap_4()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(concat!("Alpona ", env!("CARGO_PKG_VERSION"))),
                            )
                            .when(!text.is_empty(), |d| {
                                d.child(div().text_xs().text_color(t.soft).child(text))
                            }),
                    )
                    .children(act),
            )
            .when(self.kind != update::Kind::Store, |d| {
                let label = "Look for a new version when Alpona opens";
                d.child(
                    row()
                        .gap_3()
                        .child(
                            self.check("look", label.into(), Some(on), cx, move |ui, _, cx| {
                                ui.set_look(!on, cx)
                            }),
                        )
                        .child(div().text_xs().text_color(t.soft).child(format!(
                            "{label}. It asks GitHub, and installs nothing by itself."
                        ))),
                )
            })
    }

    fn size_card(&self, cx: &mut Cx) -> Div {
        let t = self.t();
        let tight = self.zoomed < self.zoom_wish - 0.01;
        let why = if tight {
            "This window has no room for more. Make it larger."
        } else {
            "For everything in Alpona."
        };
        self.card()
            .p_4()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Text size"),
                    )
                    .child(div().text_xs().text_color(t.soft).child(why)),
            )
            .child(
                self.button("smaller", "Smaller", Style2::Plain, cx, |ui, w, cx| {
                    ui.set_zoom(-1, w, cx)
                }),
            )
            .child(
                div()
                    .w(u(48.))
                    .text_center()
                    .text_sm()
                    .child(format!("{:.0}%", self.zoomed * 100.)),
            )
            .child(
                self.button("larger", "Larger", Style2::Plain, cx, |ui, w, cx| {
                    ui.set_zoom(1, w, cx)
                }),
            )
    }

    /// Above the dry-run switch once there is a new version.
    fn news_card(&self, cx: &mut Cx) -> Option<Div> {
        // On the Maintenance page the version card says the same.
        let worth = matches!(
            self.news,
            News::Found(_) | News::Working(_) | News::Ready(_)
        );
        if !worth || self.page == Page::Care {
            return None;
        }
        let (text, act) = self.news("news", cx);
        Some(
            self.card()
                .p_3()
                .mb_3()
                .gap_2()
                .items_start()
                .text_sm()
                .child(text)
                .children(act),
        )
    }

    /// What a maintenance job answered, under the job itself.
    fn said_by(&self, name: &str) -> Option<Div> {
        let t = self.t();
        let (_, state) = self.task.as_ref().filter(|x| x.0 == name)?;
        let (text, c) = match state {
            Load::Ready(Ok(x)) if x.is_empty() => ("Done.".to_owned(), t.good),
            Load::Ready(Ok(x)) => (x.chars().take(400).collect(), t.good),
            Load::Ready(Err(x)) => (x.chars().take(400).collect(), t.warn),
            _ => ("Running…".to_owned(), t.soft),
        };
        Some(div().text_xs().text_color(c).child(text))
    }

    /// Purgeable and hidden space on a Mac: look first, then free what can go.
    fn space_card(&self, cx: &mut Cx) -> Div {
        let t = self.t();
        let working = matches!(self.task, Some((_, Load::Busy)));
        let line = |name: &str, why: String, size: Option<String>, act: Option<Stateful<Div>>| {
            row()
                .gap_4()
                .py_2()
                .border_t_1()
                .border_color(t.line)
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child(name.to_owned()),
                        )
                        .child(div().text_xs().text_color(t.soft).child(why))
                        .children(self.said_by(name)),
                )
                .children(size.map(|s| div().flex_none().text_sm().child(s)))
                .children(act)
        };
        let looking = matches!(self.space, Load::Busy);
        let card = self.card().p_4().gap_2().child(
            row()
                .gap_4()
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child("Purgeable and hidden space"),
                        )
                        .child(div().text_xs().text_color(t.soft).child(
                            "Space that is used but shown in no folder. Scanning changes nothing.",
                        )),
                )
                .when(!working, |d| {
                    d.child(self.button(
                        "look-space",
                        if looking {
                            "Scanning…"
                        } else if self.space.get().is_some() {
                            "Scan again"
                        } else {
                            "Scan"
                        },
                        Style2::Main,
                        cx,
                        |ui, _, cx| ui.look_at_space(cx),
                    ))
                }),
        );
        let Some(s) = self.space.get() else {
            return card;
        };
        let bytes = s.purgeable.unwrap_or(0);
        let free = (bytes > 0 && !working).then(|| {
            self.button(
                "purge",
                "Free it…",
                Style2::Plain,
                cx,
                move |ui, window, cx| ui.free_purgeable(bytes, window, cx),
            )
        });
        let task = space::snapshot_task();
        let (snaps, snap_name) = (s.snapshots.len(), task.name);
        let drop = (snaps > 0 && !working).then(|| {
            self.button("snapshots", "Remove…", Style2::Plain, cx, |ui, w, cx| {
                ui.remove_snapshots(w, cx)
            })
        });
        let locked = self
            .scan
            .as_ref()
            .filter(|_| !self.scanning())
            .map(|s| s.unreadable.lock().unwrap().len());
        let measure = match locked {
            None => Some(
                self.button("to-map", "Open the map", Style2::Plain, cx, |ui, _, cx| {
                    ui.show(Page::Map, cx)
                }),
            ),
            Some(0) => None,
            Some(_) => Some(
                self.button("locked", "Measure…", Style2::Plain, cx, |ui, _, cx| {
                    ui.measure_locked(cx)
                }),
            ),
        };
        card.child(line(
            PURGE,
            "Caches, old snapshots and files that macOS can make or download again.".into(),
            Some(s.purgeable.map_or("Not reported".into(), human)),
            free,
        ))
        .child(line(
            snap_name,
            format!("{} Asks for an administrator password.", task.why),
            Some(if snaps == 0 { "None".into() } else { count(snaps as u64, "snapshot") }),
            drop,
        ))
        .child(line(
            "Locked folders",
            "Only an administrator can read these. Measured folders appear in the map, where you can choose items to remove.".into(),
            Some(locked.map_or("Scan the disk first".into(), |n| n.to_string())),
            measure,
        ))
        .children(s.system.iter().map(|v| {
            line(v.0, format!("{} macOS needs this, so it stays.", v.1), Some(human(v.2)), None)
        }))
    }

    fn history_page(&self, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let page = self.page("history").overflow_y_scroll().child(self.header("History", format!("Everything Alpona removed from this {COMPUTER}. Items in the {TRASH} can go back to where they were.")));
        if self.history.is_empty() {
            return self.hero("Nothing removed yet", format!("Everything Alpona removes from this {COMPUTER} is listed here, and items in the {TRASH} can go back to where they were."), false, None, None);
        }
        page.child(
            col().children(self.history.iter().take(PAST).enumerate().map(|(i, r)| {
                let o = &r.outcome;
                let back = self.can_return.get(i) == Some(&true);
                row()
                    .gap_3()
                    .h(u(34.))
                    .px_3()
                    .child(
                        self.path_line(("gone", i), short(&o.path, &self.home))
                            .flex_1()
                            .text_sm(),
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
        .children(more(self.history.len(), PAST, "older item"))
        .into_any_element()
    }

    // ------------------------------------------------------------ review sheet

    fn review_sheet(&self, r: &Review, cx: &mut Cx) -> AnyElement {
        let t = self.t();
        let s = self.scene();
        let sheet = col()
            .id("sheet")
            .role(Role::Dialog)
            .aria_label("Review")
            .track_focus(&self.sheet_focus)
            .occlude()
            .w(u(820.))
            .h(u(600.))
            .max_h(relative(0.92))
            .p_6()
            .gap_4()
            .rounded(u(24.))
            .bg(fade(scene::mix(s.deep(), s.b, 0.14), s.deep(), 170.))
            .border_1()
            .border_color(white().opacity(0.2))
            .shadow(vec![glow(black().opacity(0.5), 60., 0.)]);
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
                .with_animation(
                    "sheet-in",
                    Animation::new(Duration::from_millis(260)).with_easing(ease_out_quint()),
                    |d, k| d.opacity(k).pt(px(28. * (1. - k))),
                )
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
                        "{} would move to the {TRASH}, which frees space once you empty it. ",
                        count(trash, "item")
                    );
                }
                if gone > 0 {
                    s += &format!("{} would be deleted permanently. ", count(gone, "item"));
                }
                if admin > 0 {
                    s += &format!("{} need an administrator password. ", count(admin, "item"));
                }
                let shared = plan
                    .items
                    .iter()
                    .map(|i| i.measure.size)
                    .sum::<u64>()
                    .saturating_sub(plan.freed());
                if shared > 0 {
                    s += &format!("{} more is shared with other files. ", human(shared));
                }
                (
                    format!("Frees at least {}", human(plan.freed())),
                    if plan.items.is_empty() {
                        "Nothing here can be removed.".into()
                    } else {
                        s + if self.dry {
                            "Dry run is on: turn it off to remove them."
                        } else {
                            "Nothing has been changed yet."
                        }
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
            .rounded(u(16.))
            .border_1()
            .border_color(t.line)
            .bg(t.panel)
            .p_2();
        let line = |id: (&'static str, usize), path: &Path, note: String, c: Hsla, size: u64| {
            row()
                .gap_3()
                .h(u(28.))
                .flex_none()
                .px_2()
                .child(
                    self.path_line(id, short(path, &self.home))
                        .flex_1()
                        .text_sm(),
                )
                .child(
                    div()
                        .id((ElementId::from(id), "note"))
                        .flex_none()
                        .max_w(u(330.))
                        .truncate()
                        .text_xs()
                        .text_color(c)
                        .tooltip({
                            let (whole, scene) = (note.clone(), self.scene());
                            move |_, cx| cx.new(|_| Chip(whole.clone(), scene)).into()
                        })
                        .child(note),
                )
                .child(self.sized(size))
        };
        const MOST: usize = 300;
        let list =
            match &r.outcomes {
                Some(v) => {
                    // What did not work comes first, so the cut never hides it.
                    let bad = |o: &Outcome| matches!(o.status, Status::Failed | Status::Skipped);
                    let mut v: Vec<&Outcome> = v.iter().collect();
                    v.sort_by_key(|o| !bad(o));
                    let rest = more(v.len(), MOST, "more item");
                    list.children(v.into_iter().take(MOST).enumerate().map(|(i, o)| {
                        let bad = bad(o);
                        let note = if o.detail.is_empty() {
                            said(o).to_owned()
                        } else {
                            format!("{}: {}", said(o), o.detail)
                        };
                        line(
                            ("outcome", i),
                            &o.path,
                            note,
                            if bad { t.warn } else { t.good },
                            o.freed,
                        )
                    }))
                    .children(rest)
                }
                None => {
                    list.children(plan.refused.iter().take(MOST).enumerate().map(
                        |(n, (p, why))| line(("refused", n), p, format!("Stays: {why}"), t.warn, 0),
                    ))
                    .children(more(plan.refused.len(), MOST, "kept item"))
                    .children(plan.items.iter().take(MOST).enumerate().map(|(n, i)| {
                        let how = if i.action == Action::Trash {
                            TRASH
                        } else {
                            "Delete"
                        };
                        let clone = if i.measure.freed < i.measure.size {
                            format!(", shares {}", human(i.measure.size - i.measure.freed))
                        } else {
                            String::new()
                        };
                        line(
                            ("item", n),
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
                    })
                }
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
                (_, _, 0) => format!("Move {} to {TRASH}", count(trash, "item")),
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
                        if WINDOWS {
                            "Use the Recycle Bin instead"
                        } else {
                            "Use the Trash instead"
                        }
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
                .child(
                    row()
                        .gap_4()
                        .justify_between()
                        .child(self.header(&title, sub).flex_1().min_w_0())
                        .child(self.ornament(92., r.running)),
                )
                .child(list)
                .children(note)
                // The bar that shows this elsewhere is behind the sheet.
                .children(
                    self.note
                        .clone()
                        .map(|n| div().text_sm().text_color(t.warn).child(n)),
                )
                .child(foot),
        )
    }
}

fn said(o: &Outcome) -> &'static str {
    match (o.status, o.action) {
        (Status::WouldDo, Action::Trash) => {
            if WINDOWS {
                "Would move to Recycle Bin"
            } else {
                "Would move to Trash"
            }
        }
        (Status::WouldDo, Action::Delete) => "Would delete",
        (Status::Done, Action::Trash) => {
            if WINDOWS {
                "Moved to Recycle Bin"
            } else {
                "Moved to Trash"
            }
        }
        (Status::Done, Action::Delete) => "Deleted",
        (Status::Skipped, _) => "Skipped",
        (Status::Failed, _) => "Failed",
    }
}

impl Render for Ui {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.active = window.is_window_active();
        self.room = window.viewport_size();
        self.zoomed = self.fitting();
        window.set_rem_size(px(16. * self.zoomed));
        if self.review.is_some() && !self.sheet_focus.contains_focused(window, cx) {
            window.focus(&self.sheet_focus, cx);
        }
        let entering = self.entered.elapsed().as_secs_f32() < 1.4;
        if entering && !self.still {
            window.request_animation_frame();
        }
        // Some Linux desktops give windows no title bar, so draw what is needed to handle one.
        let framed = matches!(window.window_decorations(), Decorations::Client { .. });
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
            .on_action(cx.listener(|ui, _: &NextStop, window, cx| ui.step(false, window, cx)))
            .on_action(cx.listener(|ui, _: &PrevStop, window, cx| ui.step(true, window, cx)))
            .on_action(cx.listener(|ui, _: &Look, window, _| ui.look(window)))
            .on_action(cx.listener(|ui, _: &Larger, window, cx| ui.set_zoom(1, window, cx)))
            .on_action(cx.listener(|ui, _: &Smaller, window, cx| ui.set_zoom(-1, window, cx)))
            .on_action(cx.listener(|ui, _: &NormalSize, window, cx| ui.set_zoom(0, window, cx)))
            .on_action(cx.listener(|ui, _: &OpenMenu, _, cx| {
                let row = ui.rows.get(ui.cursor).copied();
                if let Some(id) = row.filter(|_| ui.page == Page::Map && ui.review.is_none()) {
                    ui.open_menu(ui.map_bounds.get().center(), id, cx);
                }
            }))
            .on_action(|_: &Minimise, window, _| window.minimize_window())
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .relative()
            .size_full()
            .flex()
            .text_color(t.text)
            .child(scene::backdrop(self.scene(), self.phase()))
            .child(self.sidebar(cx).into_any_element())
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(match framed {
                        true => self.frame(cx).into_any_element(),
                        false => div().h(u(14.)).flex_none().into_any_element(),
                    })
                    .child(col().flex_1().min_h_0().child(page).with_animation(
                        ("enter", self.page as usize),
                        Animation::new(Duration::from_millis(380)).with_easing(ease_out_quint()),
                        |d, k| d.opacity(k),
                    ))
                    .when(
                        !self.picked.is_empty()
                            || self.note.is_some()
                            || (self.page == Page::Map && self.scan.is_some()),
                        |d| d.child(self.collector(cx)),
                    ),
            )
            .children(self.review.as_ref().map(|r| self.review_sheet(r, cx)))
            .children(self.item_menu(cx))
            .when(framed, |d| d.children(edges()))
    }
}

/// Invisible strips that resize a window which has no frame of its own.
fn edges() -> Vec<Div> {
    use ResizeEdge::*;
    const W: f32 = 6.;
    let strip = |edge: ResizeEdge, cursor: CursorStyle| {
        div()
            .absolute()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, window, _| {
                window.start_window_resize(edge)
            })
    };
    let (w, x) = (px(W), px(W * 2.));
    vec![
        strip(Top, CursorStyle::ResizeUpDown)
            .top_0()
            .left_0()
            .right_0()
            .h(w),
        strip(Bottom, CursorStyle::ResizeUpDown)
            .bottom_0()
            .left_0()
            .right_0()
            .h(w),
        strip(Left, CursorStyle::ResizeLeftRight)
            .left_0()
            .top_0()
            .bottom_0()
            .w(w),
        strip(Right, CursorStyle::ResizeLeftRight)
            .right_0()
            .top_0()
            .bottom_0()
            .w(w),
        strip(TopLeft, CursorStyle::ResizeUpLeftDownRight)
            .top_0()
            .left_0()
            .size(x),
        strip(TopRight, CursorStyle::ResizeUpRightDownLeft)
            .top_0()
            .right_0()
            .size(x),
        strip(BottomLeft, CursorStyle::ResizeUpRightDownLeft)
            .bottom_0()
            .left_0()
            .size(x),
        strip(BottomRight, CursorStyle::ResizeUpLeftDownRight)
            .bottom_0()
            .right_0()
            .size(x),
    ]
}
