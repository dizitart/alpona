//! The look: one colour scene per page, and the ornaments painted on it. No state, no actions.
use super::Page;
use gpui::*;
use std::f32::consts::{PI, TAU};

pub const DISPLAY: &str = if cfg!(target_os = "macos") {
    "Avenir Next"
} else if cfg!(windows) {
    "Segoe UI"
} else {
    "Cantarell"
};

/// Colours of one page. White text stays readable on `top` and `low`.
#[derive(Clone, Copy)]
pub struct Scene {
    pub top: Rgba,
    pub low: Rgba,
    /// The bright pair: ornament, glow and the round button.
    pub a: Rgba,
    pub b: Rgba,
}

/// Petals of one ring: how many, inner and outer radius, half width, and how blunt the tip is.
type Ring = (usize, f32, f32, f32, f32);

pub fn scene(p: Page) -> Scene {
    let (top, low, a, b) = match p {
        Page::Map => (0x2c1273, 0x0a4a73, 0xffc24a, 0x9a6bff),
        Page::Smart => (0x4a1080, 0xa01c66, 0xff8fc0, 0x9d6bff),
        Page::Large => (0x6b1f1a, 0x8f4a0c, 0xffcb52, 0xff7a45),
        Page::Dupes => (0x07414f, 0x0a6350, 0x6ff0b8, 0x2fb6e8),
        Page::Apps => (0x152a86, 0x14609f, 0x7fdcff, 0x6d7dff),
        Page::Startup => (0x5a1557, 0xa3343c, 0xffa878, 0xff5f8d),
        Page::Care => (0x0d4650, 0x3c6413, 0xd4f26a, 0x3ecf98),
        Page::History => (0x23264f, 0x4a4486, 0xc9c4ff, 0x7d8cf0),
    };
    Scene {
        top: rgb(top),
        low: rgb(low),
        a: rgb(a),
        b: rgb(b),
    }
}

fn rings(p: Page) -> [Ring; 3] {
    match p {
        Page::Map => [
            (12, 0.30, 0.90, 0.17, 0.9),
            (12, 0.24, 0.66, 0.13, 0.9),
            (6, 0.12, 0.44, 0.13, 0.7),
        ],
        Page::Smart => [
            (16, 0.28, 0.92, 0.13, 0.5),
            (8, 0.18, 0.74, 0.19, 0.5),
            (8, 0.12, 0.46, 0.12, 0.5),
        ],
        Page::Large => [
            (9, 0.24, 0.92, 0.24, 1.0),
            (9, 0.20, 0.66, 0.17, 1.0),
            (9, 0.12, 0.42, 0.10, 0.8),
        ],
        Page::Dupes => [
            (20, 0.34, 0.90, 0.10, 0.9),
            (10, 0.18, 0.72, 0.15, 0.6),
            (10, 0.12, 0.44, 0.09, 0.6),
        ],
        Page::Apps => [
            (8, 0.26, 0.92, 0.27, 1.1),
            (8, 0.20, 0.70, 0.20, 1.1),
            (8, 0.12, 0.44, 0.12, 1.1),
        ],
        Page::Startup => [
            (24, 0.36, 0.92, 0.07, 0.3),
            (12, 0.20, 0.74, 0.12, 0.3),
            (6, 0.12, 0.46, 0.14, 0.6),
        ],
        Page::Care => [
            (14, 0.30, 0.90, 0.14, 0.7),
            (7, 0.18, 0.74, 0.21, 0.7),
            (7, 0.12, 0.46, 0.13, 0.9),
        ],
        Page::History => [
            (12, 0.40, 0.92, 0.12, 0.5),
            (12, 0.20, 0.64, 0.12, 1.0),
            (12, 0.12, 0.40, 0.07, 0.5),
        ],
    }
}

pub fn mix(a: Rgba, b: Rgba, k: f32) -> Rgba {
    let f = |a: f32, b: f32| a + (b - a) * k;
    Rgba {
        r: f(a.r, b.r),
        g: f(a.g, b.g),
        b: f(a.b, b.b),
        a: f(a.a, b.a),
    }
}

impl Scene {
    pub fn to(self, o: Scene, k: f32) -> Scene {
        Scene {
            top: mix(self.top, o.top, k),
            low: mix(self.low, o.low, k),
            a: mix(self.a, o.a, k),
            b: mix(self.b, o.b, k),
        }
    }
    /// Solid and dark: sheets, and text on bright buttons.
    pub fn deep(&self) -> Rgba {
        mix(self.top, rgb(0x000000), 0.45)
    }
}

pub fn alpha(c: Rgba, a: f32) -> Hsla {
    Hsla::from(Rgba { a, ..c })
}

pub fn fade(from: impl Into<Hsla>, to: impl Into<Hsla>, angle: f32) -> Background {
    linear_gradient(
        angle,
        linear_color_stop(from, 0.),
        linear_color_stop(to, 1.),
    )
}

pub fn glow(color: impl Into<Hsla>, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        color: color.into(),
        offset: point(px(0.), px(0.)),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset: false,
    }
}

pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(4)
}

/// Rises past 1 and settles, like a petal that opens.
fn open(t: f32) -> f32 {
    let t = t.clamp(0., 1.) - 1.;
    1. + 2.2 * t.powi(3) + 1.2 * t.powi(2)
}

/// The window's floor: a gradient with two slow lights.
pub fn backdrop(s: Scene, phase: f32) -> impl IntoElement {
    let light = |c: Rgba, a: f32, size: f32, blur: f32| {
        div()
            .absolute()
            .size(px(size))
            .rounded_full()
            .shadow(vec![glow(alpha(c, a), blur, 0.)])
    };
    let (x, y) = ((phase * 0.21).sin() * 40., (phase * 0.17).cos() * 30.);
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(fade(s.top, s.low, 155.))
        .child(
            light(s.b, 0.34, 340., 260.)
                .top(px(-190. + y))
                .right(px(-60. + x)),
        )
        .child(
            light(s.a, 0.20, 300., 280.)
                .bottom(px(-220. - y))
                .left(px(170. - x)),
        )
}

fn polar(c: Point<Pixels>, r: f32, a: f32) -> Point<Pixels> {
    point(c.x + px(r * a.sin()), c.y - px(r * a.cos()))
}

fn disc(c: Point<Pixels>, r: f32) -> Option<Path> {
    let mut b = PathBuilder::fill();
    round(&mut b, c, r);
    b.build().ok()
}

fn round(b: &mut PathBuilder, c: Point<Pixels>, r: f32) {
    let (l, e) = (point(c.x - px(r), c.y), point(c.x + px(r), c.y));
    b.move_to(l);
    b.arc_to(point(px(r), px(r)), px(0.), false, true, e);
    b.arc_to(point(px(r), px(r)), px(0.), false, true, l);
    b.close();
}

/// One petal pointing at angle `a`. `side` 0 draws all of it, 1 only its lit half.
fn petal(
    c: Point<Pixels>,
    a: f32,
    (r0, r1, w, blunt): (f32, f32, f32, f32),
    side: u8,
) -> Option<Path> {
    let at = |r: f32, off: f32| {
        let p = polar(c, r, a);
        point(p.x + px(off * a.cos()), p.y + px(off * a.sin()))
    };
    let len = r1 - r0;
    let (c1, c2) = (r0 + len * 0.22, r0 + len * (0.62 + 0.3 * blunt));
    let mut b = PathBuilder::fill();
    b.move_to(at(r0, 0.));
    b.cubic_bezier_to(at(r1, 0.), at(c1, w), at(c2, w));
    if side == 0 {
        b.cubic_bezier_to(at(r0, 0.), at(c2, -w), at(c1, -w));
    }
    b.close();
    b.build().ok()
}

/// How an ornament stands at this moment.
#[derive(Clone, Copy)]
pub struct Pose {
    /// 0 is closed, 1 is fully open.
    pub bloom: f32,
    /// Seconds; turns the rings.
    pub phase: f32,
    pub busy: bool,
}

/// The alpona itself: three rings of petals that turn against each other, dots of rice paste, and the
/// page's sign in the middle.
pub fn ornament(page: Page, s: Scene, pose: Pose, b: Bounds<Pixels>, window: &mut Window) {
    let c = b.center();
    let r = f32::from(b.size.width.min(b.size.height)) / 2.;
    let speed = if pose.busy { 0.55 } else { 0.05 };
    let white = rgb(0xffffff);
    let breathe = 1. + 0.018 * (pose.phase * if pose.busy { 3.2 } else { 0.9 }).sin();
    let looks = [
        (mix(s.b, s.top, 0.45), s.b, 0.80),
        (mix(s.a, s.b, 0.75), s.a, 0.90),
        (mix(s.a, white, 0.25), mix(s.a, white, 0.85), 0.96),
    ];
    for (i, ((n, r0, r1, w, blunt), (inner, outer, solid))) in
        rings(page).into_iter().zip(looks).enumerate()
    {
        let k = open(pose.bloom * 1.7 - i as f32 * 0.3).max(0.);
        if k < 0.02 {
            continue;
        }
        let dir = if i == 1 { -1. } else { 1. };
        let turn = pose.phase * speed * dir + (1. - k) * 0.9 * dir;
        let wave = if i == 0 { breathe } else { 2. - breathe };
        let shape = (r * r0 * k, r * r1 * k * wave, r * w * k, blunt);
        for p in 0..n {
            let a = p as f32 / n as f32 * TAU + turn + if i == 1 { PI / n as f32 } else { 0. };
            let deg = a.to_degrees().rem_euclid(360.);
            let below = point(c.x, c.y + px(r * 0.025));
            if let Some(q) = petal(below, a, shape, 0) {
                window.paint_path(q, alpha(rgb(0x000000), 0.13));
            }
            if let Some(q) = petal(c, a, shape, 0) {
                window.paint_path(q, fade(alpha(inner, solid), alpha(outer, solid), deg));
            }
            if let Some(q) = petal(c, a, shape, 1) {
                window.paint_path(q, fade(alpha(white, 0.02), alpha(white, 0.24), deg));
            }
        }
        // Rice-paste dots between the tips.
        let m = n * if i == 0 { 2 } else { 1 };
        for d in 0..m {
            let a = (d as f32 + 0.5) / m as f32 * TAU + turn;
            let big = if d % 2 == 0 { 0.011 } else { 0.007 };
            if let Some(q) = disc(polar(c, r * (r1 + 0.05).min(0.975) * k, a), r * big * k) {
                window.paint_path(q, alpha(white, 0.75));
            }
        }
    }
    let k = open(pose.bloom * 1.5);
    if k > 0.02 {
        let m = r * 0.2 * k;
        for (dy, size, bg) in [
            (0.03, 1.02, solid_background(alpha(rgb(0x000000), 0.22))),
            (0., 1., fade(mix(s.top, s.b, 0.35), s.deep(), 165.)),
        ] {
            if let Some(q) = disc(point(c.x, c.y + px(r * dy)), m * size) {
                window.paint_path(q, bg);
            }
        }
        let box_ = Bounds::centered_at(c, size(px(m), px(m)));
        icon(page, box_, white.into(), window);
    }
}

/// Page signs on a grid of 20: soft lines over a light fill. Each line has its own corner radius,
/// and one that ends where it starts is a closed shape.
pub fn icon(p: Page, b: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    type Lines = &'static [(f32, &'static [(f32, f32)])];
    let (lines, circles): (Lines, &[(f32, f32, f32)]) = match p {
        Page::Map => (
            &[
                (0., &[(10., 2.2), (10., 7.)]),
                (0., &[(12.6, 11.5), (16.8, 13.9)]),
                (0., &[(7.4, 11.5), (3.2, 13.9)]),
            ],
            &[(10., 10., 7.8), (10., 10., 3.)],
        ),
        Page::Smart => (
            // A broom.
            &[
                (0., &[(17.8, 2.2), (11.6, 8.4)]),
                (
                    2.4,
                    &[
                        (8.4, 5.8),
                        (14.2, 11.6),
                        (9.6, 18.8),
                        (1.2, 10.4),
                        (8.4, 5.8),
                    ],
                ),
                (0., &[(8.8, 11.2), (6.2, 13.8)]),
            ],
            &[],
        ),
        Page::Large => (
            &[
                (
                    3.,
                    &[
                        (3.6, 2.),
                        (12.2, 2.),
                        (16.4, 6.4),
                        (16.4, 18.),
                        (3.6, 18.),
                        (3.6, 2.),
                    ],
                ),
                (0., &[(7.4, 10.), (12.6, 10.)]),
                (0., &[(7.4, 13.8), (10.8, 13.8)]),
            ],
            &[],
        ),
        Page::Dupes => (
            &[
                (
                    3.6,
                    &[(2., 2.), (13.2, 2.), (13.2, 13.2), (2., 13.2), (2., 2.)],
                ),
                (
                    3.6,
                    &[(16.6, 6.8), (18., 6.8), (18., 18.), (6.8, 18.), (6.8, 16.6)],
                ),
            ],
            &[],
        ),
        Page::Apps => (
            &[
                (2.4, &[(2., 2.), (8.2, 2.), (8.2, 8.2), (2., 8.2), (2., 2.)]),
                (
                    2.4,
                    &[
                        (11.8, 11.8),
                        (18., 11.8),
                        (18., 18.),
                        (11.8, 18.),
                        (11.8, 11.8),
                    ],
                ),
                (
                    2.4,
                    &[(2., 11.8), (8.2, 11.8), (8.2, 18.), (2., 18.), (2., 11.8)],
                ),
            ],
            &[(14.9, 5.1, 3.2)],
        ),
        Page::Startup => (
            &[(
                2.8,
                &[
                    (11.8, 0.6),
                    (3., 11.6),
                    (9.2, 11.6),
                    (8.2, 19.4),
                    (17., 8.4),
                    (10.8, 8.4),
                    (11.8, 0.6),
                ],
            )],
            &[],
        ),
        Page::Care => (
            &[
                (0., &[(2., 5.4), (9.6, 5.4)]),
                (0., &[(16., 5.4), (18., 5.4)]),
                (0., &[(2., 14.6), (4., 14.6)]),
                (0., &[(10.4, 14.6), (18., 14.6)]),
            ],
            &[(12.8, 5.4, 3.), (7.2, 14.6, 3.)],
        ),
        Page::History => (
            &[(1.2, &[(10., 5.6), (10., 10.4), (13.2, 12.2)])],
            &[(10., 10., 7.8)],
        ),
    };
    let u = f32::from(b.size.width) / 20.;
    let at = |(x, y): (f32, f32)| point(b.origin.x + px(x * u), b.origin.y + px(y * u));
    // `d` from `a` on the way to `b`, at most half the way.
    let toward = |a: (f32, f32), b: (f32, f32), d: f32| {
        let k = (d / (b.0 - a.0).hypot(b.1 - a.1)).min(0.5);
        (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
    };
    let mut fill = PathBuilder::fill();
    let mut line = PathBuilder::stroke(px((1.9 * u).max(1.4)));
    if let PathStyle::Stroke(s) = &mut line.style {
        (s.line_cap, s.line_join) = (LineCap::Round, LineJoin::Round);
    }
    let draw = |path: &mut PathBuilder, closed_only: bool| {
        for &(r, l) in lines {
            let n = l.len() - 1;
            let closed = l[0] == l[n];
            if closed_only && !closed {
                continue;
            }
            path.move_to(at(if closed { toward(l[0], l[1], r) } else { l[0] }));
            for i in 1..n + closed as usize {
                let (corner, next) = (l[i], l[i % n + 1]);
                path.line_to(at(toward(corner, l[i - 1], r)));
                path.curve_to(at(toward(corner, next, r)), at(corner));
            }
            if closed {
                path.close();
            } else {
                path.line_to(at(l[n]));
            }
        }
        for &(x, y, r) in circles {
            round(path, at((x, y)), r * u);
        }
    };
    draw(&mut fill, true);
    draw(&mut line, false);
    for (path, color) in [(fill, color.opacity(0.28)), (line, color)] {
        if let Ok(p) = path.build() {
            window.paint_path(p, color);
        }
    }
}

/// Rings round the big button: one still, one that swells; while busy a bright arc runs instead.
pub fn halo(s: Scene, pose: Pose, b: Bounds<Pixels>, window: &mut Window) {
    let c = b.center();
    let r = f32::from(b.size.width) / 2.;
    let mut ring = |r: f32, w: f32, a0: f32, a1: f32, color: Hsla| {
        let mut p = PathBuilder::stroke(px(w));
        let mid = (a0 + a1) / 2.;
        p.move_to(polar(c, r, a0));
        for a in [mid, a1] {
            p.arc_to(point(px(r), px(r)), px(0.), false, true, polar(c, r, a));
        }
        if let Ok(p) = p.build() {
            window.paint_path(p, color);
        }
    };
    let full = TAU - 0.001;
    ring(r * 0.84, 1.5, 0., full, white().opacity(0.28));
    if pose.busy {
        let a = pose.phase * 3.4;
        ring(r * 0.84, 4., a, a + 1.5, alpha(s.a, 1.));
        ring(r * 0.84, 4., a + PI, a + PI + 0.6, alpha(s.b, 1.));
    } else {
        let k = (pose.phase / 3.2).fract();
        ring(
            r * (0.80 + 0.18 * k),
            2.,
            0.,
            full,
            white().opacity(0.35 * (1. - k)),
        );
    }
}
