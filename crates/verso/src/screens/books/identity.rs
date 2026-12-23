//! Measured V5.4.2 identity shared by Home and read-only Book Details.
//! The projection borrows source metadata; fit-down never rewrites a title.
use super::*;
use crate::ui::theme::TypeRole;

pub(super) enum Context {
    Home { landscape: bool, solo: bool },
    Details { landscape: bool },
}

pub(super) struct Identity {
    title: String,
    subtitle: String,
    author: String,
    series: String,
    title_style: TextStyle,
    subtitle_style: TextStyle,
    author_style: TextStyle,
    title_h: i32,
    subtitle_h: i32,
    author_h: i32,
    subtitle_gap: i32,
    pub height: i32,
}
impl Identity {
    pub fn measure(
        text: &mut crate::gfx::TextRenderer,
        book: &Book,
        t: &Theme,
        width: i32,
        room: i32,
        context: Context,
    ) -> Self {
        let (landscape, solo, details) = match context {
            Context::Home { landscape, solo } => (landscape, solo, false),
            Context::Details { landscape } => (landscape, false, true),
        };
        let display = book.metadata.current_title();
        let title = if display.title.trim().is_empty() {
            book.path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
        } else {
            display.title.to_owned()
        };
        let subtitle = display.subtitle.unwrap_or_default().to_owned();

        let subtitle_style = TextStyle::new(
            t.px_f32(if details || !landscape && !solo {
                14.
            } else if solo && !landscape {
                15.
            } else {
                13.
            }),
            Weight::Regular,
            Family::Serif,
        )
        .leading(if solo && !landscape {
            19. / 15.
        } else if landscape && !details {
            16. / 13.
        } else {
            18. / 14.
        });
        let author_style = t.text(TypeRole::Metadata).size(t.px_f32(11.)).leading(15. / 11.);
        let subtitle_h = if subtitle.is_empty() {
            0
        } else {
            let max_lines = if !details && !landscape && !solo { 4 } else { 2 };
            let measured = text.measure(&subtitle, subtitle_style, Some(width as f32)).1.ceil() as i32;
            if details {
                measured
            } else {
                measured.min((subtitle_style.line_height() * max_lines as f32).ceil() as i32)
            }
        };
        let mut caption = super::captions::Caption::new(book, &title);
        let has_credit = !caption.author.is_empty() || (!details && caption.has_series());
        let author_h = if has_credit { author_style.line_height().ceil() as i32 } else { 0 };
        let subtitle_gap = if subtitle_h > 0 { t.px(2.) } else { 0 };
        let mut extra = subtitle_gap + subtitle_h + if author_h > 0 { t.px(3.) + author_h } else { 0 };
        let mut title_style = t.text(TypeRole::BookTitle);
        let mut title_h = 0;
        for size in (18..=if landscape { 25 } else { 28 }).rev() {
            title_style = title_style.size(t.px_f32(size as f32));
            title_h = text.measure(&title, title_style, Some(width as f32)).1.ceil() as i32;
            if title_h + extra <= room {
                break;
            }
        }
        let (author, series) = if details {
            (caption.author.into_owned(), String::new())
        } else if caption.has_both() && title_h + extra + author_h <= room {
            let author = std::mem::take(&mut caption.author).into_owned();
            let series = caption.byline(text, author_style, width, true);
            if !series.is_empty() {
                extra += author_h;
            }
            (author, series)
        } else {
            (caption.byline(text, author_style, width, true), String::new())
        };
        Self {
            title,
            series,
            subtitle,
            author,
            title_style,
            subtitle_style,
            author_style,
            title_h,
            subtitle_h,
            author_h,
            subtitle_gap,
            height: title_h + extra,
        }
    }
    pub fn draw(&self, cx: &mut DrawCx, area: Rect, align: HAlign) {
        cx.paragraph(&self.title, self.title_style, Rect { h: self.title_h, ..area }, align);
        let mut y = area.y + self.title_h;
        if self.subtitle_h > 0 {
            y += self.subtitle_gap;
            let lines = (self.subtitle_h as f32 / self.subtitle_style.line_height()).round().max(1.) as usize;
            cx.text.draw_lines(
                cx.canvas,
                &self.subtitle,
                self.subtitle_style,
                Rect::new(area.x, y, area.w, self.subtitle_h),
                align,
                lines,
            );
            y += self.subtitle_h;
        }
        if self.author_h > 0 {
            cx.line(
                &self.author,
                self.author_style,
                Rect::new(area.x, y + cx.theme.px(3.), area.w, self.author_h),
                align,
            );
            if !self.series.is_empty() {
                cx.line(
                    &self.series,
                    self.author_style,
                    Rect::new(area.x, y + cx.theme.px(3.) + self.author_h, area.w, self.author_h),
                    align,
                );
            }
        }
    }
}
