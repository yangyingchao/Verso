//! Frozen 64A–C: full month, intrinsic centered block, legend/navigation below
//! grid in both orientations. Day logs use shared collection pagination.
use super::*;
use crate::ui::gesture::Direction;
use crate::ui::widgets::{IconButton, Toggle};
use pagination::Pages;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub(super) struct Calendar {
    pub month: Period,
    pub selected: Option<Day>,
    pub detail: bool,
    pub grouped: bool,
    pub pages: Pages,
    pub anchor: Option<usize>,
    pub(super) prev: IconButton,
    pub(super) next: IconButton,
    down: Option<Day>,
    view: Press,
    back: Press,
    toggle: Toggle,
    grid: Rect,
    weekdays: Rect,
    label: Rect,
    legend: Rect,
    summary: Rect,
    view_rect: Rect,
    back_rect: Rect,
    total: Rect,
    toggle_rect: Rect,
    cells: Vec<Rect>,
    rows: usize,
    screen: Rect,
}
impl Calendar {
    pub fn new(month: Period, grouped: bool) -> Self {
        Self {
            month,
            selected: None,
            detail: false,
            grouped,
            pages: Pages::new(0x6400),
            anchor: None,
            prev: IconButton::new(Icon::PaginationPrevious),
            next: IconButton::new(Icon::PaginationNext),
            down: None,
            view: Press::default(),
            back: Press::default(),
            toggle: Toggle::new(grouped),
            grid: Rect::default(),
            weekdays: Rect::default(),
            label: Rect::default(),
            legend: Rect::default(),
            summary: Rect::default(),
            view_rect: Rect::default(),
            back_rect: Rect::default(),
            total: Rect::default(),
            toggle_rect: Rect::default(),
            cells: Vec::new(),
            rows: 0,
            screen: Rect::default(),
        }
    }
    pub fn shown(&self, h: &History) -> Day {
        self.selected
            .filter(|d| self.month.contains(*d))
            .or_else(|| self.month.contains(h.today()).then_some(h.today()))
            .or_else(|| h.calendar(self.month).days.iter().rev().find(|(_, s)| *s > 0).map(|(d, _)| *d))
            .unwrap_or(self.month.first)
    }
    pub fn layout(&mut self, t: &Theme, area: Rect, screen: Rect, h: &History) {
        self.screen = screen;
        let wide = screen.w > screen.h;
        let calendar = h.calendar(self.month);
        self.rows = calendar.rows();
        let row_h = t.px(if wide { 34. } else { 44.66 });
        let weekday_h = t.px(if wide { 18. } else { 22. });
        let block_h = weekday_h + row_h * self.rows as i32 + t.px(88.);
        let y = area.y + (area.h - block_h) / 2;
        let full =
            Rect::new(area.x - t.px(if wide { 2. } else { 1. }), y, area.w + t.px(if wide { 4. } else { 2. }), block_h);
        self.weekdays = Rect { h: weekday_h, ..full };
        self.grid = Rect::new(full.x, self.weekdays.bottom(), full.w, row_h * self.rows as i32);
        self.cells = (0..self.rows * 7)
            .map(|i| {
                let col = self.grid.column(7, 0, i % 7);
                Rect::new(col.x, self.grid.y + (i / 7) as i32 * row_h, col.w, row_h)
            })
            .collect();
        let footer = Rect::new(area.x, self.grid.bottom(), area.w, t.px(44.));
        let right = area.right() + t.px(9.);
        let label_w = t.px(62.);
        self.next.place(Rect::new(right - t.px(44.), footer.y, t.px(44.), t.px(44.)));
        self.label = Rect::new(right - t.px(44.) - label_w, footer.y, label_w, t.px(44.));
        self.prev.place(Rect::new(self.label.x - t.px(44.), footer.y, t.px(44.), t.px(44.)));
        self.prev.size = Some(t.px(15.));
        self.next.size = Some(t.px(15.));
        self.prev.enabled = h.step(self.month, false).is_some();
        self.next.enabled = h.step(self.month, true).is_some();
        self.legend = Rect { w: self.prev.rect().x - area.x, ..footer };
        self.summary = Rect::new(area.x, footer.bottom(), area.w, t.px(44.));
        self.view_rect = Rect::new(area.right() - t.px(70.), self.summary.y, t.px(70.), t.px(44.));
        self.back_rect = ReferenceViewport::new(screen).rect(6., 0., 44., 44.);
        self.total = Rect::new(area.x, area.y + t.px(44.), area.w, t.px(if wide { 54. } else { 64. }));
        self.toggle_rect = Rect::new(area.right() - t.px(118.), self.total.y, t.px(118.), self.total.h);
        self.toggle.on = self.grouped;
        self.toggle.place(self.toggle_rect.right(), self.toggle_rect.center().y, t);
    }
    #[cfg(test)]
    pub(super) fn check_targets(&self, t: &Theme, h: &History) {
        let mut targets = self.cells.clone();
        targets.extend([self.prev.rect(), self.next.rect(), self.view_rect]);
        crate::ui::fit::check_targets(t, self.screen, &targets);
        let cal = h.calendar(self.month);
        for (i, r) in self.cells.iter().enumerate() {
            let expected = i
                .checked_sub(cal.lead)
                .and_then(|index| cal.days.get(index))
                .map(|(day, _)| *day)
                .filter(|day| *day <= h.today());
            for p in crate::ui::fit::sample_points(*r) {
                assert_eq!(self.day_at(p, h), expected);
            }
        }
    }
    fn day_at(&self, p: crate::geom::Point, h: &History) -> Option<Day> {
        let cal = h.calendar(self.month);
        let i = self.cells.iter().position(|r| r.contains(p))?;
        let (d, _) = *cal.days.get(i.checked_sub(cal.lead)?)?;
        (d <= h.today()).then_some(d)
    }
    fn step(&mut self, h: &History, forward: bool, t: &Theme) {
        if let Some(m) = h.step(self.month, forward) {
            self.month = m;
            self.anchor = Some(0);
            self.selected = None;
            self.selected = Some(self.shown(h));
            self.layout(
                t,
                Rect::new(self.summary.x, self.weekdays.y, self.summary.w, self.summary.bottom() - self.weekdays.y),
                self.screen,
                h,
            );
        }
    }
    pub fn gesture(
        &mut self,
        g: &Gesture,
        screen: Rect,
        h: &History,
        mode: crate::store::PaginationSwipe,
        cx: &mut EventCx,
    ) -> Option<bool> {
        if self.detail {
            if self.pages.gesture(g, screen, mode, cx) {
                return None;
            }
            if self.back.on_gesture(g, self.back_rect) == Some(PressEvent::Tap) {
                self.detail = false;
                return None;
            }
            if !h.day(self.shown(h)).sessions.is_empty()
                && let Some(grouped) = self.toggle.on_gesture(g)
            {
                self.grouped = grouped;
                self.anchor = Some(0);
                return Some(grouped);
            }
            return None;
        }
        if self.prev.on_gesture(g) {
            self.step(h, false, cx.theme);
            return None;
        }
        if self.next.on_gesture(g) {
            self.step(h, true, cx.theme);
            return None;
        }
        if let Gesture::Swipe { dir, from, .. } = g
            && self.grid.contains(*from)
            && matches!(dir, Direction::Left | Direction::Right)
        {
            self.step(h, *dir == Direction::Left, cx.theme);
            self.down = None;
            return None;
        }
        if self.view.on_gesture(g, self.view_rect) == Some(PressEvent::Tap) {
            self.detail = true;
            return None;
        }
        match g {
            Gesture::Down(p) => self.down = self.day_at(*p, h),
            Gesture::Tap(p) => {
                if let Some(day) = self.down.take().filter(|d| Some(*d) == self.day_at(*p, h)) {
                    self.selected = Some(day);
                    self.anchor = Some(0);
                }
            }
            _ => {}
        }
        None
    }
    pub fn draw(&mut self, cx: &mut DrawCx, area: Rect, screen: Rect, h: &History, goal: u32, status: Option<&str>) {
        let t = cx.theme;
        self.layout(t, area, screen, h);
        if self.detail {
            self.draw_detail(cx, area, screen, h);
            return;
        }
        let wide = screen.w > screen.h;
        let cal = h.calendar(self.month);
        let selected = self.shown(h);
        let partial = h.provenance.health != Health::Complete;
        for (name, col) in WEEKDAYS.iter().zip(self.weekdays.columns(7, 0)) {
            cx.line(name, sans(t, 10., Weight::Medium).gray(INK2), col, HAlign::Center);
        }
        for ((day, secs), r) in cal.days.iter().zip(self.cells[cal.lead..].iter()) {
            let future = *day > h.today();
            let met = !partial && goal > 0 && crate::stats::aggregate::shade(*secs, goal) >= 2;
            let fill = r.center_box(t.px(32.), t.px(if wide { 26. } else { 32. }));
            if !future && *secs > 0 {
                cx.canvas.fill_rounded_rect(fill, t.px_f32(2.), if met { INK } else { LINE });
            }
            if *day == selected {
                cx.canvas.stroke_rounded_rect(
                    r.center_box(t.px(40.), t.px(if wide { 32. } else { 40. })),
                    t.px_f32(3.),
                    t.px_f32(1.5),
                    INK,
                );
            }
            let (_, _, d) = crate::clock::civil_from_days(day.0);
            cx.line(
                &d.to_string(),
                sans(t, 12., Weight::Medium).gray(if met {
                    PAPER
                } else if future {
                    INK3
                } else {
                    INK
                }),
                fill,
                HAlign::Center,
            );
            if *day == h.today() {
                cx.fill(
                    Rect::new(fill.center().x - t.px(5.), fill.bottom() - t.px(4.), t.px(10.), t.hairline),
                    if met { PAPER } else { INK },
                );
            }
        }

        // Latest Calendar amendment: one band BELOW all actual date rows.
        self.prev.draw(cx);
        self.next.draw(cx);
        let (y, m, _) = crate::clock::civil_from_days(self.month.first.0);
        cx.line(
            &format!("{} {y}", &MONTHS[usize::from(m - 1)][..3]),
            sans(t, 11., Weight::Medium),
            self.label,
            HAlign::Center,
        );
        let sw = t.px(8.);
        let row_h = if !partial && goal > 0 { self.legend.h / 2 } else { self.legend.h };
        let rows = if !partial && goal > 0 {
            vec![("Read".into(), LINE), (format!("{} goal met", overview::goal_label(goal)), INK)]
        } else {
            vec![("Read".into(), LINE)]
        };
        let one_line = rows
            .iter()
            .map(|(s, _)| cx.text.width(s, sans(t, 10., Weight::Regular)).ceil() as i32 + t.px(18.))
            .sum::<i32>()
            <= self.legend.w;
        let mut x = self.legend.x;
        for (i, (label, color)) in rows.iter().enumerate() {
            let row = if one_line {
                Rect::new(x, self.legend.y, self.legend.right() - x, self.legend.h)
            } else {
                Rect::new(self.legend.x, self.legend.y + i as i32 * row_h, self.legend.w, row_h)
            };
            if *color != PAPER {
                cx.fill(Rect::new(row.x, row.center().y - sw / 2, sw, sw), *color);
            }
            let offset = if *color == PAPER { 0 } else { t.px(12.) };
            cx.line(
                label,
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect { x: row.x + offset, w: row.w - offset, ..row },
                HAlign::Left,
            );
            x += cx.text.width(label, sans(t, 10., Weight::Regular)).ceil() as i32 + t.px(18.);
        }
        cx.fill(Rect { h: t.hairline, ..self.summary }, LINE);
        let detail = h.day(selected);
        let time = if partial && detail.sessions.is_empty() { "—".into() } else { duration(detail.totals.secs) };
        let left = Rect { w: self.summary.w - t.px(70.), ..self.summary };
        let date_h = if status.is_some() { t.px(18.) } else { left.h / 2 };
        cx.line(&compact_date(selected), serif(t, 14., Weight::Medium), Rect { h: date_h, ..left }, HAlign::Left);
        let info = if partial && detail.sessions.is_empty() {
            "— · — pages · — sessions".into()
        } else {
            format!(
                "{}{} · {} · {}",
                if partial { "Recorded · " } else { "" },
                time,
                pages(detail.totals.pages),
                counted(detail.sessions.len(), "session", "sessions")
            )
        };
        cx.line(
            &info,
            sans(t, 10., Weight::Regular).gray(INK2),
            Rect { y: left.y + date_h, h: if status.is_some() { t.px(12.) } else { left.h / 2 }, ..left },
            HAlign::Left,
        );
        if let Some(message) = status {
            cx.line(
                message,
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect { y: left.y + date_h + t.px(12.), h: t.px(12.), ..left },
                HAlign::Left,
            );
        }
        cx.line("View day ›", sans(t, 11., Weight::SemiBold), self.view_rect, HAlign::Right);
    }
    fn draw_detail(&mut self, cx: &mut DrawCx, area: Rect, screen: Rect, h: &History) {
        let t = cx.theme;
        let day = self.shown(h);
        let detail = h.day(day);
        let partial = h.provenance.health != Health::Complete;
        child_back(cx, self.back_rect, area, "Calendar");
        cx.line(
            &format!("{}, {}", WEEKDAYS[(day.0 - day.monday().0) as usize], long_date(day)),
            sans(t, 11., Weight::Regular).gray(INK2),
            Rect { h: t.px(44.), ..area },
            HAlign::Right,
        );
        let total = if partial && detail.sessions.is_empty() { "—".into() } else { duration(detail.totals.secs) };
        cx.line(
            &total,
            serif(t, if screen.w > screen.h { 26. } else { 28. }, Weight::Medium),
            Rect { w: self.total.w - t.px(120.), h: t.px(37.), ..self.total },
            HAlign::Left,
        );
        let sub = if partial && detail.sessions.is_empty() {
            "— pages · — sessions".into()
        } else {
            format!("{} · {}", pages(detail.totals.pages), counted(detail.sessions.len(), "session", "sessions"))
        };
        cx.line(
            &sub,
            sans(t, 11., Weight::Regular).gray(INK2),
            Rect { y: self.total.y + t.px(37.), h: t.px(20.), ..self.total },
            HAlign::Left,
        );
        if !detail.sessions.is_empty() {
            cx.line(
                "Group by book",
                sans(t, 10., Weight::Regular),
                Rect { w: self.toggle_rect.w - Toggle::size(t).0 - t.px(4.), ..self.toggle_rect },
                HAlign::Left,
            );
            self.toggle.draw(cx);
        }
        let list_area = Rect::new(area.x, self.total.bottom(), area.w, area.bottom() - self.total.bottom());
        let groups = detail.by_book();
        let rows: Vec<_> = if self.grouped {
            groups
                .iter()
                .map(|b| {
                    let sub = match b.times {
                        Some((a, z)) => format!("{} – {}", a.h24(), z.h24()),
                        None => format!("{} sessions", b.sessions),
                    };
                    (
                        if b.title.is_empty() { "Untitled" } else { b.title }.to_string(),
                        sub,
                        b.totals.secs,
                        b.totals.pages,
                    )
                })
                .collect()
        } else {
            detail
                .sessions
                .iter()
                .map(|e| {
                    let (a, z) = e.times();
                    (
                        if e.title.is_empty() { "Untitled" } else { e.title }.to_string(),
                        format!("{} – {}", a.h24(), z.h24()),
                        e.session.secs,
                        e.session.pages,
                    )
                })
                .collect()
        };
        let heights = rows.iter().map(|(title, ..)| session_height(cx, title, list_area.w, t.px(63.))).collect();
        self.pages.layout(list_area, heights, u64::from(self.grouped), t);
        if let Some(first) = self.anchor.take() {
            self.pages.show_first(first);
        }
        if rows.is_empty() {
            cx.line(
                if partial { "No sessions in the available history." } else { "No reading recorded on this day." },
                sans(t, 12., Weight::Regular).gray(INK2),
                Rect { h: t.px(44.), ..list_area },
                HAlign::Center,
            );
        }
        for (i, r) in self.pages.rows() {
            let (title, sub, secs, pages) = &rows[i];
            session_row(cx, r, title, sub, *secs, *pages, i != self.pages.first());
        }
        self.pages.draw(screen, cx);
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self, h: &History) -> serde_json::Value {
        serde_json::json!({"month":self.month.first.to_string(),"selected":self.shown(h).to_string(),"detail":self.detail,"grouped":self.grouped,"grid":rect_json(self.grid),"rows":self.rows,"prev":rect_json(self.prev.rect()),"next":rect_json(self.next.rect()),"view_day":rect_json(self.view_rect),"back":rect_json(self.back_rect),"cells":self.cells.iter().map(|r|rect_json(*r)).collect::<Vec<_>>(),"sessions":self.pages.capture()})
    }
}
pub(super) fn session_height(cx: &mut DrawCx, title: &str, width: i32, min: i32) -> i32 {
    let t = cx.theme;
    let h =
        cx.text.measure(title, serif(t, 14., Weight::Medium).leading(19. / 14.), Some(width as f32)).1.ceil() as i32;
    (h.min(t.px(38.)) + t.px(35.)).max(min)
}
pub(super) fn session_row(cx: &mut DrawCx, r: Rect, title: &str, sub: &str, secs: u64, pages_n: u64, divider: bool) {
    let t = cx.theme;
    if divider {
        cx.fill(Rect { h: t.hairline, ..r }, LINE);
    }
    let title_h =
        cx.text.measure(title, serif(t, 14., Weight::Medium).leading(19. / 14.), Some(r.w as f32)).1.ceil() as i32;
    let title_h = title_h.min(t.px(38.));
    crate::screens::books::captions::Field::fit(
        cx.text,
        title.to_owned(),
        serif(t, 14., Weight::Medium).leading(19. / 14.),
        r.w,
        title_h,
    )
    .draw(cx, Rect::new(r.x, r.y + t.px(8.), r.w, title_h), HAlign::Left);
    let meta = Rect::new(r.x, r.y + t.px(12.) + title_h, r.w, t.px(16.));
    let trailing = format!("{} · {}", duration(secs), pages(pages_n));
    let width = cx.text.width(&trailing, sans(t, 11., Weight::Regular)).ceil() as i32;
    cx.line(
        sub,
        sans(t, 11., Weight::Regular).gray(INK2),
        Rect { w: (r.w - width - t.px(8.)).max(0), ..meta },
        HAlign::Left,
    );
    let duration = duration(secs);
    let page_text = format!(" · {}", pages(pages_n));
    let pw = cx.text.width(&page_text, sans(t, 11., Weight::Regular)).ceil() as i32;
    cx.line(&page_text, sans(t, 11., Weight::Regular).gray(INK2), meta, HAlign::Right);
    cx.line(&duration, sans(t, 11., Weight::SemiBold), Rect { w: meta.w - pw, ..meta }, HAlign::Right);
}
