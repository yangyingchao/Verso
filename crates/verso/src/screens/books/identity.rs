//! Measured V5.4.2 identity shared by Home and read-only Book Details.
//! The projection borrows source metadata; fit-down never rewrites a title.
use super::captions::{Caption, Credits, Field};
use super::*;
use crate::ui::theme::TypeRole;

pub(super) enum Context {
    Home { landscape: bool, solo: bool },
    Details { landscape: bool },
}

pub(super) struct Identity {
    title: Field,
    subtitle: Field,
    credits: Credits,
    subtitle_gap: i32,
    credit_gap: i32,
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
        let mut caption = Caption::new(book, &title);
        if details {
            caption = caption.without_series();
        }
        let credit_gap = if caption.count() > 0 { t.px(3.) } else { 0 };
        let credit_room = caption.count() * author_style.line_height() as i32;
        let subtitle_gap = if subtitle.is_empty() { 0 } else { t.px(2.) };
        let space = room - credit_gap - subtitle_gap;
        let min_title = t.text(TypeRole::BookTitle).size(t.px_f32(18.)).line_height() as i32;
        let subtitle = Field::fit(
            text,
            subtitle,
            subtitle_style,
            width,
            (space - credit_room - min_title).min(if details {
                room
            } else {
                subtitle_style.line_height() as i32 * if !landscape && !solo { 4 } else { 2 }
            }),
        );
        let title_room = space - subtitle.h - credit_room;
        let mut title_style = t.text(TypeRole::BookTitle);
        for size in (18..=if landscape { 25 } else { 28 }).rev() {
            title_style = title_style.size(t.px_f32(size as f32));
            let title_h = text.measure(&title, title_style, Some(width as f32)).1.ceil() as i32;
            if title_h <= title_room {
                break;
            }
        }
        let title = Field::fit(text, title, title_style, width, title_room.max(min_title).min(space));
        if title.clipped && !details {
            caption = Caption::new(book, "");
        }
        let credits = caption.credits(text, author_style, width, space - title.h - subtitle.h);
        let height = title.h + subtitle.h + subtitle_gap + credit_gap + credits.height();
        Self { title, subtitle, credits, subtitle_gap, credit_gap, height }
    }
    pub fn overflow(&self) -> impl Iterator<Item = (String, String)> {
        [("Title", &self.title), ("Subtitle", &self.subtitle), ("Author", &self.credits.author)]
            .into_iter()
            .filter(|(_, f)| f.clipped)
            .map(|(key, f)| (key.to_owned(), f.value.clone()))
    }
    pub fn draw(&self, cx: &mut DrawCx, area: Rect, align: HAlign) {
        self.title.draw(cx, area, align);
        let y = area.y + self.title.h + self.subtitle_gap;
        self.subtitle.draw(cx, Rect { y, ..area }, align);
        self.credits.draw(cx, Rect { y: y + self.subtitle.h + self.credit_gap, ..area }, align);
    }
}
