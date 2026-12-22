//! The ring map: geometry, hit testing and painting. Drawn like an alpona, outward from the centre.
use alpona_core::{list::Kind, scan::Tree};
use gpui::{
    Bounds, Hsla, Path, PathBuilder, Pixels, Point, Window, hsla, linear_color_stop,
    linear_gradient, point, px, rgb,
};
use std::f32::consts::{PI, TAU};

pub const DEPTH: usize = 5;
const MIN_ANGLE: f32 = 0.011;
const CENTRE: f32 = 0.27;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Node(u32),
    /// Items too thin to draw, together.
    Rest(u32),
    /// Used space that no readable folder explains.
    Hidden,
}

#[derive(Clone)]
pub struct Arc {
    pub what: What,
    pub depth: usize,
    pub a0: f32,
    pub a1: f32,
    pub color: Hsla,
    /// Folders continue beyond the last ring.
    pub more: bool,
}

/// Festival powders: marigold, vermilion, lotus, violet, sky, peacock, leaf, turmeric.
const PIGMENTS: [u32; 8] = [
    0xffb938, 0xff6a4d, 0xff6cab, 0xa57cff, 0x4eaeff, 0x2ad3c1, 0x86dd72, 0xffdf6b,
];

pub fn pigment(i: usize) -> Hsla {
    rgb(PIGMENTS[i % PIGMENTS.len()]).into()
}

pub fn grey() -> Hsla {
    hsla(0.68, 0.30, 0.74, 0.30)
}

/// Children worth showing, largest first.
pub fn sorted(tree: &Tree, id: u32) -> Vec<u32> {
    let mut v: Vec<u32> = tree
        .children(id)
        .filter(|&c| tree.nodes[c as usize].size > 0)
        .collect();
    v.sort_by_key(|&c| std::cmp::Reverse(tree.nodes[c as usize].size));
    v
}

pub fn layout(tree: &Tree, at: u32, hidden: u64) -> Vec<Arc> {
    let total = tree.nodes[at as usize].size + hidden;
    let mut out = Vec::new();
    if total == 0 {
        return out;
    }
    let scale = TAU as f64 / total as f64;
    // (folder, depth, start angle, colour of the branch)
    let mut stack = vec![(at, 0usize, 0f32, None::<Hsla>)];
    while let Some((id, depth, mut a, base)) = stack.pop() {
        let end = a + (tree.nodes[id as usize].size as f64 * scale) as f32;
        for (i, c) in sorted(tree, id).into_iter().enumerate() {
            let n = &tree.nodes[c as usize];
            let span = (n.size as f64 * scale) as f32;
            if span < MIN_ANGLE {
                break; // sorted, so all others are thinner
            }
            let color = match base {
                None => pigment(i),
                Some(b) => {
                    let step = if i % 2 == 0 { 0.035 } else { 0.065 };
                    Hsla {
                        l: (b.l + step).min(0.86),
                        s: b.s * 0.97,
                        ..b
                    }
                }
            };
            let dir = n.kind == Kind::Dir;
            out.push(Arc {
                what: What::Node(c),
                depth,
                a0: a,
                a1: a + span,
                color,
                more: dir && depth + 1 == DEPTH && !tree.children(c).is_empty(),
            });
            if dir && depth + 1 < DEPTH {
                stack.push((c, depth + 1, a, Some(color)));
            }
            a += span;
        }
        if end - a > MIN_ANGLE && depth < 3 {
            out.push(Arc {
                what: What::Rest(id),
                depth,
                a0: a,
                a1: end,
                color: grey().opacity(0.55),
                more: false,
            });
        }
    }
    if hidden > 0 {
        let span = (hidden as f64 * scale) as f32;
        out.push(Arc {
            what: What::Hidden,
            depth: 0,
            a0: TAU - span,
            a1: TAU,
            color: grey(),
            more: false,
        });
    }
    out
}

/// Ring edges as a share of the radius. Outer rings are thinner.
fn ring(depth: f32) -> f32 {
    let t = depth / DEPTH as f32;
    CENTRE + (0.955 - CENTRE) * (1.0 - (1.0 - t).powf(1.35))
}

pub fn hit(arcs: &[Arc], b: Bounds<Pixels>, p: Point<Pixels>) -> Option<Option<What>> {
    let c = b.center();
    let (x, y) = (f32::from(p.x - c.x), f32::from(p.y - c.y));
    let r = x.hypot(y) / radius(b);
    if r < CENTRE {
        return Some(None); // the centre: go up
    }
    let a = (y.atan2(x) + PI / 2.).rem_euclid(TAU);
    let depth = (0..DEPTH).find(|&d| r < ring(d as f32 + 1.))?;
    arcs.iter()
        .find(|s| s.depth == depth && a >= s.a0 && a < s.a1)
        .map(|s| Some(s.what))
}

pub fn radius(b: Bounds<Pixels>) -> f32 {
    f32::from(b.size.width.min(b.size.height)) / 2. - 6.
}

/// Radius of the middle, where the size is written. `None` before the map has a place.
pub fn hole(b: Bounds<Pixels>) -> Option<f32> {
    let r = radius(b) * CENTRE;
    (r > 10.).then_some(r)
}

/// A move into or out of a folder. `t` runs from 0 to 1.
#[derive(Clone, Copy)]
pub struct Zoom {
    pub a0: f32,
    pub a1: f32,
    pub into: bool,
    pub t: f32,
}

impl Zoom {
    fn apply(&self, a: f32) -> f32 {
        let k = 1. - (1. - self.t).powi(3);
        let from = if self.into {
            self.a0 + a / TAU * (self.a1 - self.a0)
        } else {
            ((a - self.a0) / (self.a1 - self.a0).max(1e-4) * TAU).clamp(0., TAU)
        };
        from + (a - from) * k
    }
}

fn segment(c: Point<Pixels>, r0: f32, r1: f32, a0: f32, a1: f32) -> Option<Path> {
    // Start at twelve o'clock.
    let at = |r: f32, a: f32| {
        point(
            c.x + px(r * (a - PI / 2.).cos()),
            c.y + px(r * (a - PI / 2.).sin()),
        )
    };
    let mid = (a0 + a1) / 2.; // two arcs, so a full circle also works
    let mut b = PathBuilder::fill();
    b.move_to(at(r1, a0));
    for a in [mid, a1] {
        b.arc_to(point(px(r1), px(r1)), px(0.), false, true, at(r1, a));
    }
    b.line_to(at(r0, a1));
    for a in [mid, a0] {
        b.arc_to(point(px(r0), px(r0)), px(0.), false, false, at(r0, a));
    }
    b.close();
    b.build().ok()
}

pub struct Look {
    pub hover: Option<What>,
    pub zoom: Option<Zoom>,
    /// 0 to 1 while the scan runs: a line sweeps round the centre.
    pub sweep: Option<f32>,
    pub ink: Hsla,
    /// How far the item under the pointer has risen, 0 to 1.
    pub lift: f32,
    /// 0 to 1 as a new map opens from the centre.
    pub bloom: f32,
}

pub fn paint(arcs: &[Arc], picked: &[bool], look: &Look, b: Bounds<Pixels>, window: &mut Window) {
    let (c, r) = (b.center(), radius(b));
    let gap = 0.9; // pixels, like the space between brush strokes
    for (i, s) in arcs.iter().enumerate() {
        let (mut a0, mut a1) = (s.a0, s.a1);
        if let Some(z) = look.zoom {
            (a0, a1) = (z.apply(a0), z.apply(a1));
        }
        let on = look.hover == Some(s.what);
        // Rings open one after another.
        let k = 1. - (1. - (look.bloom * 2. - s.depth as f32 * 0.22).clamp(0., 1.)).powi(3);
        if k < 0.02 {
            continue;
        }
        let r0 = r * ring(s.depth as f32) + gap;
        let r1 = r0
            + (r * ring(s.depth as f32 + 1.) - gap - r0) * k
            + if on { 5. * look.lift } else { 0. };
        let trim = (gap / r0).min((a1 - a0) * 0.25);
        if a1 - a0 < 0.002 {
            continue;
        }
        let color = match (on, look.hover.is_some()) {
            (true, _) => Hsla {
                l: (s.color.l + 0.12).min(0.9),
                ..s.color
            },
            (_, true) => s.color.opacity(1. - 0.16 * look.lift),
            _ => s.color,
        };
        if let Some(p) = segment(c, r0, r1, a0 + trim, a1 - trim) {
            // Each piece brightens towards the rim. Very wide ones have no single outward direction.
            let deg = if a1 - a0 < PI * 0.8 {
                ((a0 + a1) / 2.).to_degrees()
            } else {
                160.
            };
            let rim = Hsla {
                l: (color.l + 0.09).min(0.93),
                ..color
            };
            let root = Hsla {
                l: color.l * 0.86,
                ..color
            };
            window.paint_path(
                p,
                linear_gradient(deg, linear_color_stop(root, 0.), linear_color_stop(rim, 1.)),
            );
        }
        // Chosen items get a bright edge as well, so colour is not the only sign.
        if picked[i]
            && let Some(p) = segment(c, r1 - 4., r1, a0 + trim, a1 - trim)
        {
            window.paint_path(p, look.ink);
        }
        // Dots on the rim: there is more inside.
        if s.more && a1 - a0 > 0.03 {
            let m = (a0 + a1) / 2.;
            let d = 2.6 / r;
            if let Some(p) = segment(c, r * 0.975, r * 0.975 + 5.2, m - d, m + d) {
                window.paint_path(p, look.ink.opacity(0.6));
            }
        }
    }
    if let Some(t) = look.sweep {
        let a = t * TAU;
        // A comet with a fading tail.
        for i in 0..12 {
            let a = a - i as f32 * 0.13;
            if let Some(p) = segment(c, r * CENTRE - 7., r * CENTRE - 3., a, a + 0.135) {
                window.paint_path(p, look.ink.opacity(0.95 * (1. - i as f32 / 12.)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn hit_finds_what_is_drawn() {
        let arc = |what, depth, a0, a1| Arc {
            what,
            depth,
            a0,
            a1,
            color: grey(),
            more: false,
        };
        let arcs = [
            arc(What::Node(1), 0, 0., PI),
            arc(What::Node(2), 0, PI, TAU),
            arc(What::Node(3), 1, 0., 1.),
        ];
        let b = Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(412.), px(412.)),
        }; // radius 200
        let at = |r: f32, a: f32| point(px(206. + r * a.sin()), px(206. - r * a.cos()));
        assert_eq!(hit(&arcs, b, at(10., 0.)), Some(None));
        assert_eq!(hit(&arcs, b, at(60., 1.)), Some(Some(What::Node(1))));
        assert_eq!(hit(&arcs, b, at(60., 4.)), Some(Some(What::Node(2))));
        assert_eq!(
            hit(&arcs, b, at(200. * (ring(1.) + 0.01), 0.5)),
            Some(Some(What::Node(3)))
        );
        assert_eq!(hit(&arcs, b, at(200. * (ring(1.) + 0.01), 3.)), None);
        assert_eq!(hit(&arcs, b, at(204., 1.)), None);
    }

    #[test]
    fn zoom_starts_in_the_folder_and_ends_full() {
        let z = |t| Zoom {
            a0: 1.,
            a1: 2.,
            into: true,
            t,
        };
        assert!((z(0.).apply(0.) - 1.).abs() < 1e-5 && (z(0.).apply(TAU) - 2.).abs() < 1e-5);
        assert!((z(1.).apply(3.) - 3.).abs() < 1e-5);
    }
}
