//! Borrow the displayed book. Captions never change the index or Home summary.
use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer, TextStyle, isolate_bidi};
use crate::library::{Book, series_number};
use crate::ui::widget::DrawCx;
use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) fn title(book: &Book) -> Cow<'_, str> {
    let title = book.metadata.title.trim();
    if title.is_empty() { book.path.file_stem().unwrap_or_default().to_string_lossy() } else { Cow::Borrowed(title) }
}

pub(super) fn authors(book: &Book) -> Cow<'_, str> {
    let m = &book.metadata;
    let names = m.authors.trim();
    if !names.is_empty() || m.creators.is_empty() {
        return Cow::Borrowed(names);
    }
    Cow::Owned(m.creators.iter().map(|c| c.name.trim()).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", "))
}

/// Home and Library use different fonts and cover gaps. Both reserve the
/// same line spacing below a cover, omitting the volume only if shown above.
pub(super) fn draw_tile(
    cx: &mut DrawCx,
    book: &Book,
    area: Rect,
    heading: TextStyle,
    meta: TextStyle,
    number_badge: bool,
) {
    let mut caption = Caption::for_line(book, cx.text, heading, area.w);
    if number_badge {
        caption = caption.with_badge();
    }
    caption.draw(cx, area, &title(book), heading.leading(1.12), meta.leading(1.12), None);
}

pub(crate) struct Caption<'a> {
    author: Cow<'a, str>,
    series: &'a str,
    number: String,
}

impl<'a> Caption<'a> {
    pub(crate) fn for_line(book: &'a Book, text: &mut TextRenderer, style: TextStyle, width: i32) -> Self {
        let title = &book.metadata.title;
        let visible = if title.contains('(') && text.width(title, style) <= width as f32 { title.as_str() } else { "" };
        Self::new(book, visible)
    }

    pub(crate) fn new(book: &'a Book, visible_title: &str) -> Self {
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

    pub(super) fn without_series(mut self) -> Self {
        self.series = "";
        self.number.clear();
        self
    }

    fn with_badge(mut self) -> Self {
        self.number.clear();
        self
    }

    fn has_series(&self) -> bool {
        !self.series.is_empty()
    }

    fn has_both(&self) -> bool {
        !self.series.is_empty() && !self.author.is_empty()
    }

    /// On a single line, shorten the two names independently so the volume
    /// stays attached to the series. A visible badge already carries it.
    fn compact_byline(&self, text: &mut TextRenderer, style: TextStyle, width: i32) -> String {
        if self.series.is_empty() {
            return self.author.to_string();
        }
        let suffix = if self.number.is_empty() { String::new() } else { format!(" · {}", isolate_bidi(&self.number)) };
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

    pub(super) fn full_byline(&self) -> String {
        if self.series.is_empty() {
            return self.author.to_string();
        }
        let mut result = String::new();
        if !self.author.is_empty() {
            result.push_str(&isolate_bidi(&self.author));
            result.push_str(" · ");
        }
        result.push_str(&isolate_bidi(self.series));
        if !self.number.is_empty() {
            result.push_str(" · Book ");
            result.push_str(&isolate_bidi(&self.number));
        }
        result
    }

    fn series_text(&self) -> String {
        if self.number.is_empty() {
            self.series.to_owned()
        } else {
            format!("{}\u{a0}·\u{a0}{}", isolate_bidi(self.series), isolate_bidi(&self.number))
        }
    }

    // Reserve one line per present credit before growing the title.
    pub(crate) fn count(&self) -> i32 {
        i32::from(self.has_series()) + i32::from(!self.author.is_empty())
    }

    pub(crate) fn credits(mut self, text: &mut TextRenderer, style: TextStyle, width: i32, room: i32) -> Credits {
        let line = style.line_height() as i32;
        if self.has_both() && room + 1 < line * 2 {
            let style = fit_inline(text, &format!("{} · {}", self.author, self.series_text()), style, width);
            let value = self.compact_byline(text, style, width);
            return Credits {
                author: Field::single(value, style, room),
                series: Field::single(String::new(), style, 0),
            };
        }
        let author_room = room - if self.has_series() { line } else { 0 };
        let author = Field::fit(text, std::mem::take(&mut self.author).into_owned(), style, width, author_room);
        let remaining = room - author.h;
        let mut series = Field::fit(text, self.series_text(), style, width, remaining);
        if series.clipped && !self.number.is_empty() {
            // Refit the last visible line with its volume reserved.
            let start = if series.lines > 1 {
                text.line_starts(self.series, series.style, width).get(series.lines - 1).copied().unwrap_or(0)
            } else {
                0
            };
            let prefix = &self.series[..start];
            self.series = &self.series[start..];
            let tail = self.compact_byline(text, series.style, width);
            series.value = if prefix.is_empty() { tail } else { format!("{}\n{tail}", prefix.trim_end()) };
        }
        Credits { author, series }
    }

    // Grid captions start on the same baseline. Other hosts can centre the whole block.
    pub(crate) fn draw(
        self,
        cx: &mut DrawCx,
        area: Rect,
        title: &str,
        heading: TextStyle,
        meta: TextStyle,
        centered: Option<HAlign>,
    ) {
        let natural = heading.line_height() + self.count() as f32 * meta.line_height();
        let ratio = (area.h as f32 / natural).clamp(0.88, 1.);
        let heading = heading.size(heading.size * ratio);
        let meta = meta.size(meta.size * ratio);
        let line = meta.line_height() as i32;
        let reserve = (self.count() * line).min((area.h - heading.line_height() as i32).max(0));
        let first = Field::fit(cx.text, title.to_owned(), heading, area.w, area.h - reserve);
        let credits = self.credits(cx.text, meta, area.w, area.h - first.h);
        let y = if centered.is_some() { area.y + (area.h - first.h - credits.height()) / 2 } else { area.y };
        let align = centered.unwrap_or(HAlign::Left);
        first.draw(cx, Rect { y, ..area }, align);
        credits.draw(cx, Rect { y: y + first.h, ..area }, align);
    }
}

pub(crate) fn fit_inline(text: &mut TextRenderer, value: &str, style: TextStyle, width: i32) -> TextStyle {
    let measured = text.width(value, style);
    if measured <= width as f32 || measured == 0. {
        return style;
    }
    style.size(style.size * ((width as f32 - 1.) / measured).clamp(0.88, 1.))
}

/// Fit whole shaped lines, trying one smaller size only if wrapping is insufficient.
pub(crate) struct Field {
    pub value: String,
    pub style: TextStyle,
    pub lines: usize,
    pub h: i32,
    pub clipped: bool,
}
impl Field {
    fn single(value: String, style: TextStyle, room: i32) -> Self {
        let h = if value.is_empty() { 0 } else { room.clamp(0, style.line_height() as i32) };
        Self { value, style, lines: 1, h, clipped: false }
    }

    pub fn fit(text: &mut TextRenderer, value: String, mut style: TextStyle, width: i32, room: i32) -> Self {
        if value.is_empty() || room <= 0 {
            let mut field = Self::single(value, style, room);
            field.clipped = !field.value.is_empty();
            return field;
        }
        let measure = |text: &mut TextRenderer, style| text.measure(&value, style, Some(width as f32)).1.ceil() as i32;
        let mut need = measure(text, style);
        if need > room {
            style = style.size((style.size * 0.88).max(12_f32.min(style.size)));
            need = measure(text, style);
        }
        let line = style.line_height().max(1.) as i32;
        let lines = (room.min(need) / line).max(1) as usize;
        let h = (lines as i32 * line).min(room);
        Self { value, style, lines, h, clipped: need > h }
    }

    pub fn draw(&self, cx: &mut DrawCx, r: Rect, align: HAlign) {
        if self.h > 0 {
            cx.text.draw_lines(cx.canvas, &self.value, self.style, Rect { h: self.h, ..r }, align, self.lines);
        }
    }
}
pub(crate) struct Credits {
    pub author: Field,
    pub series: Field,
}
impl Credits {
    pub fn height(&self) -> i32 {
        self.author.h + self.series.h
    }
    pub fn draw(&self, cx: &mut DrawCx, r: Rect, align: HAlign) {
        self.author.draw(cx, r, align);
        self.series.draw(cx, Rect { y: r.y + self.author.h, ..r }, align);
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
        assert_eq!(clipped.compact_byline(&mut text, style, 110), "River · 2.5");
        assert_eq!(clipped.with_badge().compact_byline(&mut text, style, 110), "River");
        b.metadata.series_index = "III".into();
        assert_eq!(Caption::new(&b, &b.metadata.title).compact_byline(&mut text, style, 110), "River · III");
        assert_eq!(title(&b), "Glass (River, Book 2.5) (2026)");
    }

    #[test]
    fn compact_series_without_author_or_volume_stands_alone() {
        let mut b = book(1);
        b.metadata.authors.clear();
        b.metadata.series = "الثلاثية".into();
        b.metadata.series_index.clear();
        let mut text = TextRenderer::new();
        let caption = Caption::new(&b, "");
        assert_eq!(caption.compact_byline(&mut text, Theme::for_dpi(167).small, 900), "الثلاثية");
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
    fn credits_wrap_before_clipping_and_keep_a_fractional_volume() {
        let mut b = book(2);
        b.metadata.authors = "Nguyễn Minh An, Trần Thu Hà".into();
        b.metadata.series = "Hành trình đến những vùng đất chưa được đặt tên".into();
        b.metadata.series_index = "02.50".into();
        let mut text = TextRenderer::new();
        let style = Theme::for_dpi(167).caption.size(18.).leading(1.3);
        let fit = Caption::new(&b, "").credits(&mut text, style, 304, 130);
        assert!(!fit.author.clipped && !fit.series.clipped);
        assert!(fit.series.lines > 1 && fit.series.value.ends_with("2.5"));
        let compact = Caption::new(&b, "").credits(&mut text, style, 130, 48);
        assert!(compact.series.value.ends_with("2.5") && compact.height() <= 48);
    }

    #[test]
    fn measured_credits_preserve_graphemes_and_the_volume() {
        let mut b = book(2);
        b.metadata.series = "a\u{302}\u{301}".repeat(35);
        b.metadata.authors = "Nguyễn Minh An, Trần Thu Hà".into();
        b.metadata.series_index = "02.50".into();
        let mut text = TextRenderer::new();
        let style = Theme::for_dpi(167).caption;
        let line = Caption::new(&b, "").compact_byline(&mut text, style, 195);
        assert!(line.starts_with("Ng") && line.ends_with("\u{301}… · 2.5"), "{line}");
        assert!(text.width(&line, style) <= 195.);
    }
}
