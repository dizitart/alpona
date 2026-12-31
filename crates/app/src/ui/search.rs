//! The search field: typing, input methods, selection and the clipboard.
use super::*;
use std::ops::Range;

/// Where the text is being edited. Offsets are bytes in `Ui::query`.
#[derive(Default)]
pub struct Edit {
    /// Where the selection began, and where the cursor is.
    anchor: usize,
    head: usize,
    /// What an input method is still composing.
    marked: Option<Range<usize>>,
    /// The drawn text, for clicks and for the input method's window.
    line: Option<(ShapedLine, Point<Pixels>)>,
}

fn from_utf16(s: &str, at: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        if n >= at {
            return i;
        }
        n += c.len_utf16();
    }
    s.len()
}

fn to_utf16(s: &str, at: usize) -> usize {
    s[..at].encode_utf16().count()
}

impl Ui {
    fn selected(&self) -> Range<usize> {
        // The text may have been cleared since.
        let (a, b) = (self.edit.anchor, self.edit.head);
        let n = self.query.len();
        a.min(b).min(n)..a.max(b).min(n)
    }

    fn put_cursor(&mut self, at: usize, keep: bool, cx: &mut Context<Self>) {
        self.edit.head = at;
        if !keep {
            self.edit.anchor = at;
        }
        cx.notify();
    }

    fn bytes(&self, r: &Range<usize>) -> Range<usize> {
        from_utf16(&self.query, r.start)..from_utf16(&self.query, r.end)
    }

    fn units(&self, r: &Range<usize>) -> Range<usize> {
        to_utf16(&self.query, r.start)..to_utf16(&self.query, r.end)
    }

    /// The single way the text changes. Returns where the new text begins.
    fn write(&mut self, at: Option<Range<usize>>, text: &str, cx: &mut Context<Self>) -> usize {
        let r = at
            .map(|r| self.bytes(&r))
            .or(self.edit.marked.take())
            .unwrap_or(self.selected());
        let r = r.start.min(self.query.len())..r.end.min(self.query.len());
        let text = text.replace(['\n', '\r'], " ");
        self.query.replace_range(r.clone(), &text);
        self.edit.marked = None;
        self.put_cursor(r.start + text.len(), false, cx);
        self.cursor = 0;
        self.relayout();
        r.start
    }

    /// Keys that edit or move. Letters come through the input handler below. True if it was used.
    // ponytail: moves by character, not by word or by joined emoji.
    pub(super) fn search_key(&mut self, k: &Keystroke, cx: &mut Context<Self>) -> bool {
        let (sel, shift) = (self.selected(), k.modifiers.shift);
        let head = self.edit.head.min(self.query.len());
        let left = self.query[..head]
            .char_indices()
            .next_back()
            .map_or(0, |c| c.0);
        let right = self.query[head..]
            .chars()
            .next()
            .map_or(head, |c| head + c.len_utf8());
        let far = k.modifiers.platform;
        match k.key.as_str() {
            "backspace" | "delete" => {
                if sel.is_empty() {
                    self.edit.anchor = head;
                    self.edit.head = if k.key == "delete" { right } else { left };
                }
                self.write(None, "", cx);
            }
            "home" => self.put_cursor(0, shift, cx),
            "end" => self.put_cursor(self.query.len(), shift, cx),
            "left" if far => self.put_cursor(0, shift, cx),
            "right" if far => self.put_cursor(self.query.len(), shift, cx),
            "left" if !shift && !sel.is_empty() => self.put_cursor(sel.start, false, cx),
            "right" if !shift && !sel.is_empty() => self.put_cursor(sel.end, false, cx),
            "left" => self.put_cursor(left, shift, cx),
            "right" => self.put_cursor(right, shift, cx),
            _ => return false,
        }
        true
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.edit.anchor = 0;
        self.put_cursor(self.query.len(), true, cx);
    }

    pub(super) fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        let sel = self.selected();
        if sel.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.query[sel].to_owned()));
        if cut {
            self.write(None, "", cx);
        }
    }

    pub(super) fn paste_text(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
            self.write(None, &text, cx);
        }
    }

    /// A press or a drag in the field.
    pub(super) fn point_at(&mut self, p: Point<Pixels>, keep: bool, cx: &mut Context<Self>) {
        if let Some((line, from)) = &self.edit.line {
            let at = line.closest_index_for_x(p.x - from.x).min(self.query.len());
            self.put_cursor(at, keep, cx);
        }
    }

    /// The text with its cursor, selection and underlined composition.
    pub(super) fn search_text(&self, select: Hsla, cx: &mut Context<Self>) -> impl IntoElement {
        let (ui, text) = (cx.entity(), SharedString::from(self.query.clone()));
        let (sel, marked) = (self.selected(), self.edit.marked.clone());
        let (head, focus) = (
            self.edit.head.min(self.query.len()),
            self.search_focus.clone(),
        );
        canvas(
            |_, _, _| (),
            move |b, _, window, cx| {
                let style = window.text_style();
                let run = |len, line: bool| TextRun {
                    len,
                    font: style.font(),
                    color: style.color,
                    background_color: None,
                    underline: line.then(|| UnderlineStyle {
                        color: Some(style.color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    strikethrough: None,
                };
                let m = marked.unwrap_or(0..0);
                let runs: Vec<_> = [
                    run(m.start, false),
                    run(m.len(), true),
                    run(text.len() - m.end, false),
                ]
                .into_iter()
                .filter(|r| r.len > 0)
                .collect();
                let size = style.font_size.to_pixels(window.rem_size());
                let line = window.text_system().shape_line(text, size, &runs, None);
                // Long text slides so that the cursor stays in view.
                let slide = (line.x_for_index(head) + px(2.) - b.size.width).max(px(0.));
                let from = point(b.left() - slide, b.top());
                let bar = |x0: Pixels, x1: Pixels| {
                    Bounds::from_corners(
                        point(from.x + x0, b.top()),
                        point(from.x + x1, b.bottom()),
                    )
                };
                if focus.is_focused(window) {
                    if sel.is_empty() {
                        let x = line.x_for_index(head);
                        window.paint_quad(fill(bar(x, x + px(1.5)), style.color));
                    } else {
                        let (x0, x1) = (line.x_for_index(sel.start), line.x_for_index(sel.end));
                        window.paint_quad(fill(bar(x0, x1), select));
                    }
                }
                line.paint(from, b.size.height, TextAlign::Left, None, window, cx)
                    .ok();
                window.handle_input(&focus, ElementInputHandler::new(b, ui.clone()), cx);
                ui.update(cx, |ui, _| ui.edit.line = Some((line, from)));
            },
        )
        .w_full()
        .h(rems(1.25))
    }
}

impl EntityInputHandler for Ui {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        real: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.bytes(&r);
        *real = Some(self.units(&r));
        Some(self.query[r].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.units(&self.selected()),
            reversed: self.edit.head < self.edit.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.edit.marked.as_ref().map(|r| self.units(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.edit.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write(r, text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        inner: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = self.write(r, text, cx);
        self.edit.marked = (!text.is_empty()).then(|| start..start + text.len());
        if let Some(i) = inner {
            self.edit.anchor = start + from_utf16(text, i.start);
            self.edit.head = start + from_utf16(text, i.end);
        }
    }

    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        b: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.bytes(&r);
        let (line, from) = self.edit.line.as_ref()?;
        Some(Bounds::from_corners(
            point(from.x + line.x_for_index(r.start), b.top()),
            point(from.x + line.x_for_index(r.end), b.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let (line, from) = self.edit.line.as_ref()?;
        let at = line.closest_index_for_x(p.x - from.x).min(self.query.len());
        Some(to_utf16(&self.query, at))
    }
}
