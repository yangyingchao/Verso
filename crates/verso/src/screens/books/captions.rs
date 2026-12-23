//! Borrow the displayed book. Captions never change the index or Home summary.
use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer, TextStyle, isolate_bidi};
use crate::library::{Book, series_number};
use crate::ui::widget::DrawCx;
use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn title(book: &Book) -> Cow<'_, str> {
    let title = book.metadata.title.trim();
    if title.is_empty() { book.path.file_stem().unwrap_or_default().to_string_lossy() } else { Cow::Borrowed(title) }
}

fn authors(book: &Book) -> Cow<'_, str> {
    let m = &book.metadata;
    let names = m.authors.trim();
    if !names.is_empty() || m.creators.is_empty() {
        return Cow::Borrowed(names);
    }
    Cow::Owned(m.creators.iter().map(|c| c.name.trim()).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", "))
}

pub(super) struct Caption<'a> {
    pub(super) author: Cow<'a, str>,
    series: &'a str,
    number: String,
}

impl<'a> Caption<'a> {
    pub(super) fn for_line(book: &'a Book, text: &mut TextRenderer, style: TextStyle, width: i32) -> Self {
        let title = &book.metadata.title;
        let visible = if title.contains('(') && text.width(title, style) <= width as f32 { title.as_str() } else { "" };
        Self::new(book, visible)
    }

    pub(super) fn new(book: &'a Book, visible_title: &str) -> Self {
        let m = &book.metadata;
        let mut series = m.series.trim();
        let mut number = if series.is_empty() { String::new() } else { series_number(&m.series_index) };
        // Only suppress an explicit, complete series credit. Substrings and
        // title guesses (including years) are not reliable series tags.
        if !series.is_empty() && visible_title.contains('(') {
            let credit = if number.is_empty() { format!("({series})") } else { format!("({series}, Book {number})") };
            if visible_title.contains(&credit) {
                series = "";
            }
        }
        if series.is_empty() {
            number.clear();
        }
        Self { author: authors(book), series, number }
    }

    pub(super) fn with_badge(mut self) -> Self {
        self.number.clear();
        self
    }

    pub(super) fn has_series(&self) -> bool {
        !self.series.is_empty()
    }

    pub(super) fn has_both(&self) -> bool {
        !self.series.is_empty() && !self.author.is_empty()
    }

    /// On a single line, shorten the two names independently so the volume
    /// stays attached to the series. A visible badge already carries it.
    pub(super) fn byline(&self, text: &mut TextRenderer, style: TextStyle, width: i32, compact: bool) -> String {
        if self.series.is_empty() {
            return self.author.to_string();
        }
        let suffix = if self.number.is_empty() {
            String::new()
        } else if compact {
            format!(" · {}", isolate_bidi(&self.number))
        } else {
            format!(" · Book {}", isolate_bidi(&self.number))
        };
        if self.author.is_empty() && suffix.is_empty() {
            return self.series.to_owned();
        }
        let separator = if self.author.is_empty() { "" } else { " · " };
        let room = width as f32 - text.width(&suffix, style) - text.width(separator, style) - 1.;
        let author_w = text.width(&self.author, style);
        let series_w = text.width(self.series, style);
        let author_room = (room - series_w).max(room * 0.5).min(author_w);
        let series = shorten(text, style, self.series, room - author_room);
        if series.is_empty() {
            return self.author.to_string();
        }
        let author = shorten(text, style, &self.author, author_room);
        if author.is_empty() && !self.author.is_empty() {
            return self.author.to_string();
        }
        format!("{}{separator}{}{suffix}", isolate_bidi(&author), isolate_bidi(&series))
    }

    pub(super) fn draw(
        mut self,
        cx: &mut DrawCx,
        area: Rect,
        title: &str,
        heading: TextStyle,
        meta: TextStyle,
        search: bool,
    ) {
        let t = cx.theme;
        let three_lines = area.h >= t.px(27.);
        let split = self.has_both() && three_lines;
        let heading_h = if search && !split {
            t.px(24.).min(area.h * 2 / 3)
        } else if three_lines {
            (area.h + 2) / 3
        } else {
            area.h / 2
        };
        let first = Rect { h: heading_h, ..area };
        if search && !split {
            cx.paragraph(title, heading.leading(1.2), first, HAlign::Left);
        } else {
            cx.line(title, heading, first, HAlign::Left);
        }
        let mut rest = Rect { y: first.bottom(), h: area.h - first.h, ..area };
        if three_lines && (!search || split) {
            let row = Rect { h: rest.h / 2, ..rest };
            if split {
                cx.line(&self.author, meta, row, HAlign::Left);
                self.author = Cow::Borrowed("");
                rest.y += row.h;
                rest.h -= row.h;
            } else {
                rest = row;
            }
        }
        let line = self.byline(cx.text, meta, rest.w, true);
        cx.line(&line, meta, rest, HAlign::Left);
    }
}

fn shorten<'a>(text: &mut TextRenderer, style: TextStyle, name: &'a str, width: f32) -> Cow<'a, str> {
    if name.is_empty() || text.width(name, style) <= width {
        return Cow::Borrowed(name);
    }
    let ends: Vec<_> = name.grapheme_indices(true).skip(1).map(|(i, _)| i).collect();
    let count = ends.partition_point(|&i| text.width(&format!("{}…", &name[..i]), style) <= width);
    if count == 0 {
        return Cow::Borrowed("");
    }
    Cow::Owned(format!("{}…", name[..ends[count - 1]].trim_end()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Creator, selection_tests::book};
    use crate::ui::theme::Theme;

    #[test]
    fn repeated_series_is_suppressed_only_when_the_whole_credit_is_visible() {
        let mut b = book(1);
        b.metadata.title = "Glass (River, Book 2.5) (2026)".into();
        b.metadata.series = "River".into();
        b.metadata.series_index = "02.50".into();
        b.metadata.authors.clear();
        let mut text = TextRenderer::new();
        let style = Theme::for_dpi(167).caption;
        assert!(!Caption::for_line(&b, &mut text, style, 500).has_series());
        let clipped = Caption::for_line(&b, &mut text, style, 110);
        assert_eq!(clipped.byline(&mut text, style, 110, true), "River · 2.5");
        assert_eq!(clipped.with_badge().byline(&mut text, style, 110, true), "River");
        b.metadata.series_index = "III".into();
        assert_eq!(Caption::new(&b, &b.metadata.title).byline(&mut text, style, 110, true), "River · III");
        assert_eq!(title(&b), "Glass (River, Book 2.5) (2026)");
    }

    #[test]
    fn missing_title_and_author_use_only_explicit_fallbacks() {
        let mut b = book(1);
        b.path = "/books/First (2025).epub".into();
        b.metadata.title.clear();
        b.metadata.authors.clear();
        b.metadata.creators =
            ["An, V.", " ", "Lê Y"].map(|name| Creator { name: name.into(), ..Default::default() }).into();
        assert_eq!(title(&b), "First (2025)");
        assert_eq!(authors(&b), "An, V., Lê Y");
        b.metadata.authors = "An, V. & Lê Y".into();
        assert_eq!(authors(&b), "An, V. & Lê Y");
    }

    #[test]
    fn measured_credits_preserve_graphemes_and_the_volume() {
        let mut b = book(2);
        b.metadata.series = "a\u{302}\u{301}".repeat(35);
        b.metadata.authors = "Nguyễn Minh An, Trần Thu Hà".into();
        b.metadata.series_index = "02.50".into();
        let mut text = TextRenderer::new();
        let style = Theme::for_dpi(167).caption;
        let line = Caption::new(&b, "").byline(&mut text, style, 195, true);
        assert!(line.starts_with("Ng") && line.ends_with("\u{301}… · 2.5"), "{line}");
        assert!(text.width(&line, style) <= 195.);
    }
}
