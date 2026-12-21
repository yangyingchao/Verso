//! How settings pages are laid out: a page's sections, measured and placed
//! in one column, or two in landscape (`page`); and the switch row and the
//! tap-zone picture, also drawn by setup and the Developer screen.
use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer};
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::Toggle;

use super::model::{Kind, Row, RowId, Section};

// The vertical rhythm, in millimetres: a section is a label, a control and
// a gray note, and sections are a gap apart.
/// Choices and buttons.
pub(super) const CONTROL_MM: f32 = 8.0;
/// A section label's strip above its control.
pub(super) const LABEL_MM: f32 = 5.5;
/// From a control to its note.
pub(super) const NOTE_GAP_MM: f32 = 1.5;
/// Between sections.
pub(super) const SECTION_GAP_MM: f32 = 5.0;
/// Between rows of a section on a page.
const ROW_GAP_MM: f32 = 3.0;
/// A switch's label line, level with its toggle.
const SWITCH_LINE_MM: f32 = 6.0;
/// Between a page's two columns in landscape.
const COLUMN_GAP_MM: f32 = 10.0;

fn measure_note(t: &Theme, text: &mut TextRenderer, note: &str, w: i32) -> i32 {
    text.measure(note, t.small.gray(INK2), Some(w as f32)).1.ceil() as i32
}

/// A button wide enough for the longest of `labels`, at most half of `w`.
fn measure_button(t: &Theme, text: &mut TextRenderer, labels: &[&str], w: i32) -> i32 {
    let widest = labels.iter().map(|l| text.width(l, t.button)).fold(0.0_f32, f32::max);
    (widest.ceil() as i32 + t.mm(8.0)).min(w / 2)
}

/// Where one row of a page went; the parts it doesn't have are empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Placed {
    /// The whole row.
    pub(super) rect: Rect,
    /// A choice's label above its segments, a switch's beside its toggle.
    pub(super) label: Rect,
    /// The segments, the switch's line (its toggle at the right end), the
    /// button, or the custom row.
    pub(super) control: Rect,
    pub(super) note: Rect,
}

#[derive(Debug, PartialEq)]
pub(super) struct PageLayout {
    pub(super) labels: Vec<(&'static str, Rect)>,
    /// Every row of every section, in order.
    pub(super) rows: Vec<Placed>,
}

impl Placed {
    /// Moved by `(dx, dy)`; the parts the row doesn't have stay empty.
    fn moved(self, dx: i32, dy: i32) -> Self {
        let m = |r: Rect| if r == Rect::default() { r } else { Rect { x: r.x + dx, y: r.y + dy, ..r } };
        Self { rect: m(self.rect), label: m(self.label), control: m(self.control), note: m(self.note) }
    }
}

/// Places a page's `sections` in `area`: top to bottom, or in two columns
/// (landscape) of about equal height, the first sections on the left and
/// none split between them. `custom` measures a custom row at a width.
pub(super) fn page(
    t: &Theme,
    text: &mut TextRenderer,
    sections: &[Section],
    area: Rect,
    two_columns: bool,
    custom: &mut dyn FnMut(RowId, i32, &mut TextRenderer) -> i32,
) -> PageLayout {
    let mut out = PageLayout { labels: Vec::new(), rows: Vec::new() };
    if !two_columns {
        place_sections(t, text, sections, area, custom, &mut out);
        return out;
    }
    let w = (area.w - t.mm(COLUMN_GAP_MM)) / 2;
    let (left, right) = (Rect { w, ..area }, Rect { x: area.right() - w, w, ..area });
    // Each section is measured once, from the top of the left column, then
    // moved into place: both columns are `w` wide, so only where it goes
    // depends on the split.
    let laid: Vec<(PageLayout, i32)> = sections
        .iter()
        .map(|s| {
            let mut one = PageLayout { labels: vec![], rows: vec![] };
            let h = place_section(t, text, s, (left.x, 0, w), custom, &mut one);
            (one, h)
        })
        .collect();
    let heights: Vec<i32> = laid.iter().map(|&(_, h)| h).collect();
    let gap = t.mm(SECTION_GAP_MM);
    let run = |hs: &[i32]| hs.iter().sum::<i32>() + gap * (hs.len() as i32 - 1).max(0);
    // The fewest on the left that keeps the taller column lowest; a single
    // section stays on the left.
    let split =
        (1..sections.len()).min_by_key(|&k| run(&heights[..k]).max(run(&heights[k..]))).unwrap_or(sections.len());
    let (mut column, mut y) = (left, left.y);
    for (i, (section, h)) in laid.into_iter().enumerate() {
        if i == split {
            (column, y) = (right, right.y);
        } else if i > 0 {
            y += gap;
        }
        let dx = column.x - left.x;
        out.labels.extend(section.labels.into_iter().map(|(label, r)| (label, Rect { x: r.x + dx, y: r.y + y, ..r })));
        out.rows.extend(section.rows.into_iter().map(|p| p.moved(dx, y)));
        y += h;
    }
    out
}

fn place_sections(
    t: &Theme,
    text: &mut TextRenderer,
    sections: &[Section],
    column: Rect,
    custom: &mut dyn FnMut(RowId, i32, &mut TextRenderer) -> i32,
    out: &mut PageLayout,
) {
    let mut y = column.y;
    for (i, section) in sections.iter().enumerate() {
        if i > 0 {
            y += t.mm(SECTION_GAP_MM);
        }
        y = place_section(t, text, section, (column.x, y, column.w), custom, out);
    }
}

/// Places a section from `(x, y)`, `w` wide; returns its bottom.
fn place_section(
    t: &Theme,
    text: &mut TextRenderer,
    section: &Section,
    (x, mut y, w): (i32, i32, i32),
    custom: &mut dyn FnMut(RowId, i32, &mut TextRenderer) -> i32,
    out: &mut PageLayout,
) -> i32 {
    if let Some(label) = section.label {
        out.labels.push((label, Rect::new(x, y, w, t.mm(LABEL_MM))));
        y += t.mm(LABEL_MM);
    }
    for (i, row) in section.rows.iter().enumerate() {
        if i > 0 {
            y += row_gap(t, &section.rows[i - 1], row);
        }
        let placed = place_row(t, text, row, (x, y, w), custom);
        y = placed.rect.bottom();
        out.rows.push(placed);
    }
    y
}

/// The space between two rows of a section: none between links, which
/// read as one list, and a note's gap above a note row.
fn row_gap(t: &Theme, above: &Row, row: &Row) -> i32 {
    match (&above.kind, &row.kind) {
        (Kind::Link { .. }, Kind::Link { .. }) => 0,
        (_, Kind::Note) => t.mm(NOTE_GAP_MM),
        _ => t.mm(ROW_GAP_MM),
    }
}

/// A row's parts: a choice's label, segments and note below; a switch's
/// label beside its toggle and the note below; a button beside its note
/// where the note keeps 40 mm, else below it.
fn place_row(
    t: &Theme,
    text: &mut TextRenderer,
    row: &Row,
    (x, y, w): (i32, i32, i32),
    custom: &mut dyn FnMut(RowId, i32, &mut TextRenderer) -> i32,
) -> Placed {
    // The note's height: the tallest of its texts at width `w`.
    let note_h = |text: &mut TextRenderer, w: i32| {
        row.note.iter().chain(&row.variants).map(|n| measure_note(t, text, n, w)).max().unwrap_or(0)
    };
    let control_h = t.mm(CONTROL_MM);
    let mut p = Placed::default();
    match &row.kind {
        Kind::Choice { .. } => {
            p.label = Rect::new(x, y, w, t.mm(LABEL_MM));
            p.control = Rect::new(x, p.label.bottom(), w, control_h);
            if row.note.is_some() {
                p.note = Rect::new(x, p.control.bottom() + t.mm(NOTE_GAP_MM), w, note_h(text, w));
            }
        }
        Kind::Switch { .. } => {
            let line = t.mm(SWITCH_LINE_MM);
            let label_w = w - Toggle::size(t).0 - t.mm(3.0);
            // The note starts just below the label, as under a one-line label.
            let top = if text.width(&row.label, t.body) <= label_w as f32 {
                p.label = Rect::new(x, y, label_w, line);
                y + line
            } else {
                let h = text.measure(&row.label, t.body, Some(label_w as f32)).1.ceil() as i32;
                p.label = Rect::new(x, y + t.mm(1.0), label_w, h);
                y + t.mm(1.5) + h
            };
            p.control = Rect::new(x, y, w, line);
            let h = if row.note.is_some() { note_h(text, w) } else { 0 };
            p.note = Rect::new(x, top, w, h);
        }
        Kind::Button { .. } => {
            if row.note.is_none() {
                p.control = Rect::new(x, y, w, control_h);
            } else {
                let button_w = measure_button(t, text, &[&row.label], w);
                let note_w = w - button_w - t.mm(3.0);
                if note_w >= t.mm(40.0) {
                    p.note = Rect::new(x, y, note_w, note_h(text, note_w));
                    p.control = Rect::new(x + w - button_w, y, button_w, control_h);
                } else {
                    p.note = Rect::new(x, y, w, note_h(text, w));
                    p.control = Rect::new(x, p.note.bottom() + t.mm(2.0), w, control_h);
                }
            }
        }
        Kind::Picker { .. } => p.control = Rect::new(x, y, w, t.row),
        Kind::Link { sub, .. } => p.control = Rect::new(x, y, w, if sub.is_some() { t.row2 } else { t.row }),
        Kind::Note => p.note = Rect::new(x, y, w, note_h(text, w)),
        Kind::Custom => {
            p.control = Rect::new(x, y, w, custom(row.id, w, text));
            if row.note.is_some() {
                p.note = Rect::new(x, p.control.bottom() + t.mm(NOTE_GAP_MM), w, note_h(text, w));
            }
        }
    }
    let bottom = [p.label, p.control, p.note].iter().map(Rect::bottom).max().unwrap_or(y);
    p.rect = Rect::new(x, y, w, bottom - y);
    p
}

/// A switch row in a column `w` wide from `x`: its label beside the toggle
/// (on two lines when it needs them) and a note below. Places the toggle;
/// returns the next row's top.
pub(in crate::screens) fn switch_row(
    cx: &mut DrawCx,
    toggle: &mut Toggle,
    (label, note): (&str, &str),
    x: i32,
    y: i32,
    w: i32,
) -> i32 {
    let t = cx.theme;
    let label_w = w - Toggle::size(t).0 - t.mm(3.0);
    // The note starts just below the label, as under a one-line label.
    let top = if cx.text.width(label, t.body) <= label_w as f32 {
        cx.line(label, t.body, Rect::new(x, y, label_w, t.mm(6.0)), HAlign::Left);
        y + t.mm(6.0)
    } else {
        let h = cx.text.measure(label, t.body, Some(label_w as f32)).1.ceil() as i32;
        cx.paragraph(label, t.body, Rect::new(x, y + t.mm(1.0), label_w, h), HAlign::Left);
        y + t.mm(1.5) + h
    };
    toggle.place(x + w, y + t.mm(3.0), t);
    toggle.draw(cx);
    let style = t.small.gray(INK2);
    let note_h = cx.text.measure(note, style, Some(w as f32)).1.ceil() as i32;
    cx.paragraph(note, style, Rect::new(x, top, w, note_h), HAlign::Left);
    top + note_h + t.mm(SECTION_GAP_MM)
}

/// Single-column editorial pages. Whole groups stay together when they fit;
/// oversized groups repeat their passive heading on each complete-row page.
pub(super) fn editorial(
    t: &Theme,
    text: &mut TextRenderer,
    sections: &[Section],
    area: Rect,
    inline_guidance: bool,
    compact: bool,
    custom: &mut dyn FnMut(RowId, i32, &mut TextRenderer) -> i32,
) -> Vec<(Vec<usize>, PageLayout)> {
    let mut measured = Vec::new();
    for (si, section) in sections.iter().enumerate() {
        for row in &section.rows {
            let mut p = Placed::default();
            let mut h = match row.kind {
                Kind::Link { sub: Some(_), .. } => t.px(64.),
                Kind::Custom => custom(row.id, area.w, text),
                Kind::Note => row.note.as_ref().map_or(0, |n| measure_note(t, text, n, area.w)) + t.px(8.),
                _ => t.px(44.),
            };
            if !matches!(row.kind, Kind::Custom | Kind::Note) {
                let label_w = area.w
                    - match &row.kind {
                        Kind::Switch { .. } => Toggle::size(t).0 + t.px(12.),
                        Kind::Link { value, .. } => {
                            value.as_ref().map_or(t.px(22.), |v| text.width(v, t.body).ceil() as i32 + t.px(32.))
                        }
                        Kind::Picker { options, selected } => selected
                            .and_then(|i| options.get(i))
                            .map_or(t.px(22.), |o| text.width(o.name, t.body).ceil() as i32 + t.px(32.)),
                        _ => 0,
                    };
                let label_h = text.measure(&row.label, t.body, Some(label_w.max(t.px(64.)) as f32)).1.ceil() as i32;
                h = h.max(label_h + t.px(12.));
                p.label = Rect::new(0, 0, label_w.max(t.px(64.)), h);
            }
            p.control = Rect::new(0, 0, area.w, h);
            if matches!(row.kind, Kind::Note) {
                p.note = Rect::new(0, t.px(4.), area.w, h - t.px(8.));
            } else if inline_guidance && let Some(note) = &row.note {
                let note_h = std::iter::once(note)
                    .chain(&row.variants)
                    .map(|note| measure_note(t, text, note, area.w))
                    .max()
                    .unwrap_or(0);
                p.note = Rect::new(0, h + t.px(4.), area.w, note_h);
                h += note_h + t.px(12.);
            }
            if row.service_icon.is_some() {
                let label_w = area.w - t.px(78.);
                let note_style = t.text(crate::ui::theme::TypeRole::Metadata).size(t.px_f32(10.)).leading(1.5);
                let label_style = t.text(crate::ui::theme::TypeRole::Label).size(t.px_f32(13.));
                let label_h = text.measure(&row.label, label_style, Some(label_w as f32)).1.ceil() as i32;
                let note_h = row
                    .note
                    .as_ref()
                    .map_or(0, |note| text.measure(note, note_style, Some(label_w as f32)).1.ceil() as i32);
                h = t.px(44.).max(label_h + note_h + t.px(12.));
                p.control = if matches!(row.kind, Kind::Link { .. }) {
                    Rect::new(0, 0, area.w, h)
                } else {
                    Rect::new(area.w - t.px(44.), (h - t.px(44.)) / 2, t.px(44.), t.px(44.))
                };
                p.label = Rect::new(
                    t.px(26.),
                    if note_h > 0 { t.px(4.) } else { 0 },
                    label_w,
                    if note_h > 0 { label_h + t.px(4.) } else { h },
                );
                p.note = Rect::new(t.px(26.), p.label.bottom(), label_w, note_h);
            }
            if row.compact {
                p.control.w = (text.width(&row.label, t.button).ceil() as i32 + t.px(32.)).min(area.w);
                if p.note.h > 0 {
                    let note_h = p.note.h;
                    p.note.y = 0;
                    p.control.y = note_h + t.px(12.);
                }
            }
            if row.end_aligned {
                p.control.x = area.w - p.control.w;
            }
            p.rect = Rect::new(0, 0, area.w, h);
            measured.push((si, p));
        }
    }
    let heading_h = t.px(if compact { 24. } else { 32. });
    let group_gap = t.px(if compact { 16. } else { 12. });
    let total: i32 = measured.iter().map(|(_, p)| p.rect.h).sum::<i32>()
        + sections.iter().map(|s| if s.label.is_some() { heading_h } else { 0 }).sum::<i32>()
        + sections.len().saturating_sub(1) as i32 * group_gap;
    let budget = area.h - if total > area.h { t.px(44.) } else { 0 };
    let blank = || PageLayout { labels: vec![], rows: vec![Placed::default(); measured.len()] };
    let mut pages = Vec::new();
    let mut layout = blank();
    let mut visible = Vec::new();
    let mut y = area.y;
    let mut previous = None;
    for (i, (si, p)) in measured.iter().enumerate() {
        let section = &sections[*si];
        let first = previous != Some(*si);
        let heading = if section.label.is_some() { heading_h } else { 0 };
        let group: i32 =
            measured.iter().skip(i).take_while(|(s, _)| s == si).map(|(_, p)| p.rect.h).sum::<i32>() + heading;
        let gap = if first && !visible.is_empty() { group_gap } else { 0 };
        if !visible.is_empty()
            && ((first && group <= budget && y - area.y + gap + group > budget)
                || y - area.y + gap + if first { heading } else { 0 } + p.rect.h > budget)
        {
            pages.push((visible, layout));
            visible = Vec::new();
            layout = blank();
            y = area.y;
            previous = None;
        }
        if previous != Some(*si) {
            if !visible.is_empty() {
                y += group_gap;
            }
            if let Some(label) = section.label {
                layout.labels.push((label, Rect::new(area.x, y, area.w, heading)));
                y += heading;
            }
        }
        // Keep final actions in the same compact reading flow as their guidance.
        let moved = p.moved(area.x, y);
        layout.rows[i] = moved;
        visible.push(i);
        y += p.rect.h;
        previous = Some(*si);
    }
    pages.push((visible, layout));
    // The owner explicitly requests the Orientation grid to fill its usable
    // page. Other Settings groups retain their intrinsic B3 row spacing.
    if let Some(index) =
        sections.iter().flat_map(|s| &s.rows).position(|r| r.id == "orientation" && matches!(r.kind, Kind::Custom))
    {
        for (visible, layout) in &mut pages {
            if !visible.contains(&index) {
                continue;
            }
            let last = visible.iter().map(|i| layout.rows[*i].rect.bottom()).max().unwrap();
            let spare = (area.y + budget - t.px(8.) - last).max(0);
            for &i in visible.iter() {
                let p = &mut layout.rows[i];
                if i == index {
                    p.control.h += spare;
                    p.rect.h += spare;
                    if !p.note.is_empty() {
                        p.note.y += spare;
                    }
                } else if i > index {
                    *p = p.moved(0, spare);
                }
            }
        }
    }
    if !compact && pages.len() > 1 {
        for (visible, layout) in &mut pages {
            distribute_editorial(t, sections, area.y + budget, visible, layout);
        }
    }
    pages
}

/// Reuse the accepted whole-row spacing; footer allocation remains with Pages.
fn distribute_editorial(t: &Theme, sections: &[Section], bottom: i32, visible: &[usize], layout: &mut PageLayout) {
    let rows: Vec<_> =
        sections.iter().enumerate().flat_map(|(section, s)| s.rows.iter().map(move |row| (section, row))).collect();
    let last = *visible.last().expect("a content page has a row");
    let bottom_action = sections[rows[last].0].bottom;
    let bottom = bottom - if bottom_action { t.px(12.) } else { 0 };
    let spare = (bottom - layout.rows[last].rect.bottom()).max(0);
    let stretch = visible.iter().filter(|i| !sections[rows[**i].0].bottom).count().max(1) as i32;
    let (mut used, mut slots) = (0, 0);
    let mut bands = Vec::new();
    for &i in visible.iter() {
        let extra = if sections[rows[i].0].bottom {
            0
        } else {
            slots += 1;
            spare * slots / stretch - used
        };
        bands.push((i, used, extra));
        used += extra;
    }
    for (_, heading) in &mut layout.labels {
        heading.y += bands
            .iter()
            .filter(|(i, _, _)| layout.rows[*i].rect.bottom() <= heading.y)
            .map(|(_, _, extra)| extra)
            .sum::<i32>();
    }
    for (i, offset, extra) in bands {
        let p = &mut layout.rows[i];
        *p = p.moved(0, offset);
        let full_row = matches!(rows[i].1.kind, Kind::Switch { .. } | Kind::Link { .. } | Kind::Picker { .. })
            && rows[i].1.service_icon.is_none()
            && p.control.h == p.rect.h;
        p.rect.h += extra;
        if full_row {
            p.control.h += extra;
            if p.label.h > 0 {
                p.label.h += extra;
            }
        } else {
            // Intrinsic diagrams, notes and explicit action buttons retain their size.
            for part in [&mut p.control, &mut p.label, &mut p.note] {
                if part.h > 0 {
                    part.y += extra / 2;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::widgets::ButtonKind;

    fn lay(t: &Theme, text: &mut TextRenderer, sections: &[Section], area: Rect, two: bool) -> PageLayout {
        page(t, text, sections, area, two, &mut |_, _, _| t.mm(10.0))
    }

    #[test]
    fn compact_footer_keeps_guidance_above_action_and_uses_pagination_budget() {
        let mut text = TextRenderer::new();
        for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
            let t = super::super::shell::theme(&Theme::for_dpi(167), screen);
            let area = Rect::new(16, 44, screen.w - 32, screen.h - 44);
            for count in [1, 12] {
                let sections = [
                    Section::labelled(
                        "Content",
                        (0..count).map(|_| Row::switch("show", "Include text files", true)).collect(),
                    ),
                    Section::new(vec![
                        Row::button("save", "Save & rescan", ButtonKind::Primary)
                            .compact()
                            .note("Rescans Library. Files stay on disk."),
                    ])
                    .at_bottom(),
                ];
                let pages = editorial(&t, &mut text, &sections, area, true, false, &mut |_, _, _| 0);
                let budget_bottom = area.bottom() - if pages.len() > 1 { t.px(44.) } else { 0 };
                let (visible, layout) = pages.last().unwrap();
                let footer = layout.rows[*visible.last().unwrap()];
                assert_eq!(footer.control.x, area.x);
                assert!(footer.control.w < area.w);
                assert!(footer.note.bottom() < footer.control.y);
                assert!(footer.control.bottom() <= budget_bottom);
                if visible.len() > 2 {
                    let previous = layout.rows[visible[visible.len() - 2]];
                    assert!(footer.rect.y - previous.rect.bottom() <= t.px(12.), "no forced empty action spacer");
                }
                for pair in visible.windows(2) {
                    assert!(layout.rows[pair[0]].rect.bottom() <= layout.rows[pair[1]].rect.y);
                }
            }
        }
    }

    #[test]
    fn rows_never_overlap_and_notes_keep_room_for_their_tallest_variant() {
        let (t, mut text) = (Theme::for_dpi(167), TextRenderer::new());
        let long = "A note long enough to wrap over several lines on a 6 inch screen, \
                    so that the rows below it would move if it had only the room it needs now.";
        let wrapping = "A switch label long enough to need a second line beside its toggle";
        let sections = [
            Section::labelled(
                "Section",
                vec![
                    Row::choice("choice", "Choice", vec!["One", "Two"], Some(0)).note("Short.").variants([long]),
                    Row::switch("switch", wrapping, true).note(long),
                    Row::switch("plain", "Plain", false),
                ],
            ),
            Section::new(vec![
                Row::button("beside", "Button", ButtonKind::Secondary).note(long),
                Row::button("across", "Button", ButtonKind::Secondary),
                Row::custom("custom", "Custom"),
            ]),
        ];
        let area = Rect::new(33, 118, 534, 649);
        let layout = lay(&t, &mut text, &sections, area, false);
        assert_eq!(layout.labels, [("Section", Rect::new(33, 118, 534, t.mm(LABEL_MM)))]);
        assert!(layout.rows[0].rect.y >= layout.labels[0].1.bottom());
        for pair in layout.rows.windows(2) {
            assert!(pair[0].rect.bottom() + t.mm(ROW_GAP_MM) <= pair[1].rect.y, "{pair:?}");
        }
        for p in &layout.rows {
            for part in [p.label, p.control, p.note].into_iter().filter(|r| r.h > 0) {
                assert!(p.rect.contains_rect(&part), "{part:?} outside {:?}", p.rect);
            }
            assert!(p.control.intersect(&p.note).is_none() && p.label.intersect(&p.note).is_none(), "{p:?}");
        }
        let [choice, switch, plain, beside, across, custom] = layout.rows[..] else { panic!("six rows") };
        assert_eq!(choice.note.h, measure_note(&t, &mut text, long, choice.note.w));
        assert!(choice.note.h > measure_note(&t, &mut text, "Short.", choice.note.w));
        assert!(switch.label.h > t.mm(SWITCH_LINE_MM) && plain.rect.h == t.mm(SWITCH_LINE_MM));
        assert!(beside.note.right() < beside.control.x && beside.control.right() == area.right());
        assert_eq!(across.control.w, area.w);
        assert_eq!(custom.control.h, t.mm(10.0));
    }

    /// Measuring each section once and moving it gives what placing each
    /// column's sections in it does.
    #[test]
    fn landscape_moves_sections_measured_once() {
        let (t, mut text) = (Theme::for_dpi(167), TextRenderer::new());
        let long = "A note long enough to wrap over several lines in a column of a landscape page.";
        let sections = [
            Section::labelled(
                "First",
                vec![
                    Row::choice("choice", "Choice", vec!["One", "Two"], Some(0)).note("Short.").variants([long]),
                    Row::switch("switch", "A switch label long enough to wrap beside its toggle", true).note(long),
                ],
            ),
            Section::new(vec![Row::button("beside", "Button", ButtonKind::Secondary).note(long)]),
            Section::labelled("Third", vec![Row::link("a", "Link"), Row::link("b", "Link"), Row::text("n", long)]),
            Section::new(vec![Row::button("across", "Button", ButtonKind::Secondary), Row::custom("c", "")]),
        ];
        let area = Rect::new(33, 118, 734, 449);
        let layout = lay(&t, &mut text, &sections, area, true);
        let w = (area.w - t.mm(COLUMN_GAP_MM)) / 2;
        let (left, right) = (Rect { w, ..area }, Rect { x: area.right() - w, w, ..area });
        let firsts: Vec<usize> = sections
            .iter()
            .scan(0, |n, s| {
                *n += s.rows.len();
                Some(*n - s.rows.len())
            })
            .collect();
        let k = firsts.iter().filter(|&&first| layout.rows[first].rect.x == left.x).count();
        assert!(k > 0 && k < sections.len(), "both columns used");
        let mut placed = PageLayout { labels: vec![], rows: vec![] };
        let mut custom = |_, _, _: &mut TextRenderer| t.mm(10.0);
        place_sections(&t, &mut text, &sections[..k], left, &mut custom, &mut placed);
        place_sections(&t, &mut text, &sections[k..], right, &mut custom, &mut placed);
        assert_eq!(layout, placed);
    }

    #[test]
    fn landscape_balances_two_columns_without_splitting_a_section() {
        let (t, mut text) = (Theme::for_dpi(167), TextRenderer::new());
        let area = Rect::new(33, 118, 734, 449);
        let section = |ids: &[RowId]| Section::new(ids.iter().map(|&id| Row::custom(id, "")).collect());
        let columns = |layout: &PageLayout| layout.rows.iter().map(|p| p.rect.x).collect::<Vec<_>>();
        let (left, right) = (area.x, area.right() - (area.w - t.mm(COLUMN_GAP_MM)) / 2);
        // A tall section alone on the left, three short ones on the right.
        let sections = [section(&["a", "b", "c", "d"]), section(&["e"]), section(&["f"]), section(&["g"])];
        let layout = lay(&t, &mut text, &sections, area, true);
        assert_eq!(columns(&layout), [left, left, left, left, right, right, right]);
        assert_eq!(layout.rows[4].rect.y, area.y);
        // Four alike: two each.
        let sections = [section(&["a"]), section(&["b"]), section(&["c"]), section(&["d"])];
        let layout = lay(&t, &mut text, &sections, area, true);
        assert_eq!(columns(&layout), [left, left, right, right]);
        // One section stays in the left column, as wide as with others.
        let layout = lay(&t, &mut text, &[section(&["a", "b"])], area, true);
        assert_eq!(columns(&layout), [left, left]);
        assert_eq!(layout.rows[0].rect.w, area.right() - right);
    }
}
