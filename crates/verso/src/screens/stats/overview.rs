//! Frozen 63A–C editorial Overview. All buckets/totals/streaks come from
//! aggregate::History; tick density alone adapts. Goal and streak scope is today.
use super::*;
use crate::ui::widgets::{Button, ButtonKind, IconButton, Step, Stepper};
const MAX_GOAL: u32 = crate::store::MAX_DAILY_GOAL_MINS;
const SPANS: [Span; 4] = [Span::Week, Span::Month, Span::Year, Span::AllTime];
const LABELS: [&str; 4] = ["Week", "Month", "Year", "All-time"];
pub(super) struct Overview {
    pub period: Period,
    pub goal: u32,
    pub picker: bool,
    span_picker: bool,
    selector: Press,
    choices: [Press; 4],
    change: Press,
    done: Button,
    retry: Press,
    pub prev: IconButton,
    pub next: IconButton,
    pub stepper: Stepper,
    area: Rect,
    nav: Rect,
    label: Rect,
    total: Rect,
    chart: Rect,
    metrics: Rect,
    daily: Rect,
    selector_rect: Rect,
    choices_rect: Rect,
    pub(super) change_rect: Rect,
    pub(super) done_rect: Rect,
    retry_rect: Rect,
    wide: bool,
}
impl Overview {
    pub fn new(t: &Theme, period: Period, goal: u32) -> Self {
        Self {
            period,
            goal,
            picker: false,
            span_picker: false,
            selector: Press::default(),
            choices: Default::default(),
            change: Press::default(),
            done: Button::control("Done", ButtonKind::Secondary),
            retry: Press::default(),
            prev: IconButton::new(Icon::PaginationPrevious),
            next: IconButton::new(Icon::PaginationNext),
            stepper: Stepper::control("", t),
            area: Rect::default(),
            nav: Rect::default(),
            label: Rect::default(),
            total: Rect::default(),
            chart: Rect::default(),
            metrics: Rect::default(),
            daily: Rect::default(),
            selector_rect: Rect::default(),
            choices_rect: Rect::default(),
            change_rect: Rect::default(),
            done_rect: Rect::default(),
            retry_rect: Rect::default(),
            wide: false,
        }
    }
    pub fn place(&mut self, t: &Theme, area: Rect, screen: Rect) {
        self.wide = screen.w > screen.h;
        self.area = area;
        self.nav = Rect { h: t.px(48.), ..area };
        self.selector_rect = Rect { w: t.px(70.), h: t.px(44.), ..area };
        self.choices_rect = Rect::new(area.x, area.y + t.px(45.), area.w, t.px(44.));
        if self.wide {
            self.total = Rect::new(area.x, self.nav.bottom(), t.px(140.), t.px(62.));
            self.metrics = Rect::new(area.x, self.total.bottom(), t.px(140.), t.px(94.));
            self.chart = Rect::new(area.x + t.px(158.), self.nav.bottom(), area.w - t.px(158.), t.px(150.));
            self.daily = Rect::new(
                area.x,
                self.metrics.bottom() + t.px(4.),
                area.w,
                (area.bottom() - self.metrics.bottom() - t.px(4.)).max(t.px(90.)),
            );
        } else {
            self.total = Rect::new(area.x, self.nav.bottom(), area.w, t.px(64.));
            self.chart = Rect::new(area.x, self.total.bottom(), area.w, t.px(126.));
            self.metrics = Rect::new(area.x, self.chart.bottom(), area.w, t.px(52.));
            self.daily = Rect::new(
                area.x,
                self.metrics.bottom(),
                area.w,
                (area.bottom() - self.metrics.bottom()).max(t.px(82.)),
            );
        }
        self.change_rect = Rect::new(self.daily.right() - t.px(88.), self.daily.y, t.px(88.), t.px(44.));
        self.done_rect = Rect::new(self.daily.right() - t.px(64.), self.daily.y, t.px(64.), t.px(44.));
        self.retry_rect = Rect::new(self.daily.right() - t.px(44.), self.daily.y - t.px(44.), t.px(44.), t.px(44.));
        self.done.place_with_hit(self.done_rect.center_box(self.done_rect.w, t.px(34.)), self.done_rect);
        // Preserve the pressed side across frames; 40px glyphs sit in full targets.
        let step = Rect::new(self.daily.right() - t.px(140.), self.daily.y + t.px(44.), t.px(140.), t.px(44.));
        self.stepper.place_control(step, t);
        self.stepper.place(step, t.control_target());
    }
    fn controls(&mut self, cx: &mut DrawCx, h: &History) {
        let t = cx.theme;
        let style = sans(t, 12., Weight::Medium).tabular_numbers();
        let samples: Vec<String> = match self.period.span {
            Span::Week => MONTHS.iter().map(|m| format!("31 {} – 31 {} 9999", &m[..3], &m[..3])).collect(),
            Span::Month => MONTHS.iter().map(|m| format!("{m} 9999")).collect(),
            Span::Year => vec!["9999".into()],
            Span::AllTime => vec!["0001 – 9999".into()],
        };
        let width = samples.iter().map(|s| cx.text.width(s, style).ceil() as i32).max().unwrap() + t.px(6.);
        let right = self.nav.right() + t.px(9.);
        self.next.place(Rect::new(right - t.px(44.), self.nav.y, t.px(44.), t.px(44.)));
        self.label = Rect::new(right - t.px(44.) - width, self.nav.y, width, t.px(44.));
        self.prev.place(Rect::new(self.label.x - t.px(44.), self.nav.y, t.px(44.), t.px(44.)));
        self.prev.size = Some(t.px(15.));
        self.next.size = Some(t.px(15.));
        self.prev.enabled = h.step(self.period, false).is_some();
        self.next.enabled = h.step(self.period, true).is_some();
        self.prev.draw(cx);
        self.next.draw(cx);
        cx.line(&period_label(self.period), style, self.label, HAlign::Center);
        let i = SPANS.iter().position(|&s| s == self.period.span).unwrap();
        cx.line(&format!("{} ⌄", LABELS[i]), sans(t, 12., Weight::SemiBold), self.selector_rect, HAlign::Left);
    }
    pub fn gesture(&mut self, g: &Gesture, h: &History, failed: Option<u32>) -> Option<u32> {
        if self.span_picker {
            for (i, r) in self.choices_rect.columns(4, 0).iter().enumerate() {
                if self.choices[i].on_gesture(g, *r) == Some(PressEvent::Tap) {
                    self.period = h.period(SPANS[i]);
                    self.span_picker = false;
                    return None;
                }
            }
            if matches!(g, Gesture::Tap(_) | Gesture::Swipe { .. }) {
                self.span_picker = false;
            }
            return None;
        }
        if self.selector.on_gesture(g, self.selector_rect) == Some(PressEvent::Tap) {
            self.span_picker = true;
            return None;
        }
        if self.prev.on_gesture(g)
            && let Some(p) = h.step(self.period, false)
        {
            self.period = p;
        }
        if self.next.on_gesture(g)
            && let Some(p) = h.step(self.period, true)
        {
            self.period = p;
        }
        if failed.is_some() && self.retry.on_gesture(g, self.retry_rect) == Some(PressEvent::Tap) {
            return Some(self.goal);
        }
        if !self.picker {
            if self.change.on_gesture(g, self.change_rect) == Some(PressEvent::Tap) {
                self.picker = true;
            }
            return None;
        }
        if self.done.on_gesture(g) {
            self.picker = false;
            return None;
        }
        self.stepper.can_less = self.goal > 0;
        self.stepper.can_more = self.goal < MAX_GOAL;
        // R07 deliberately has no hold-repeat. Cancel the shared repeat state.
        if matches!(g, Gesture::LongPress(_)) {
            self.stepper.on_gesture(&Gesture::Cancel(self.stepper.rect().center()));
            return None;
        }
        if let Some(step) = self.stepper.on_gesture(g) {
            self.goal = stepped_goal(self.goal, step);
            return Some(self.goal);
        }
        None
    }
    pub fn dismiss(&mut self) -> bool {
        if self.span_picker {
            self.span_picker = false;
            true
        } else if self.picker {
            self.picker = false;
            true
        } else {
            false
        }
    }
    pub fn draw(&mut self, cx: &mut DrawCx, h: &History, failed: Option<u32>, status: Option<&str>) {
        self.controls(cx, h);
        let t = cx.theme;
        let summary = h.summary(self.period);
        let partial = h.provenance.health != Health::Complete;
        let value = if partial && summary.totals.secs == 0 { "—".into() } else { duration(summary.totals.secs) };
        let size = if self.wide { 26. } else { 30. };
        let mut style = serif(t, size, Weight::Medium).tracking(-0.025);
        if cx.text.width(&value, style) > self.total.w as f32 {
            style = style.size(t.px_f32(if self.wide { 19. } else { 25. }));
        }
        cx.line(&value, style, Rect { h: t.px(40.), ..self.total }, HAlign::Left);
        let n = summary.days_read;
        let caption = format!(
            "{} · {n} reading {}",
            if partial { "Recorded time" } else { "Time read" },
            if n == 1 { "day" } else { "days" }
        );
        cx.line(
            &caption,
            sans(t, 11., Weight::Regular).gray(INK2),
            Rect { y: self.total.y + t.px(40.), h: t.px(20.), ..self.total },
            HAlign::Left,
        );
        let cells = [
            (if n == 0 { "—".into() } else { duration(summary.secs_per_reading_day()) }, "Avg / reading day"),
            (
                if partial && summary.totals.pages == 0 { "—".into() } else { grouped(summary.totals.pages) },
                "Pages read",
            ),
            (if partial { "—".into() } else { summary.books_finished.to_string() }, "Books finished"),
        ];
        cx.fill(Rect { h: t.hairline, ..self.metrics }, LINE);
        let slots = if self.wide {
            vec![
                Rect { h: t.px(44.), ..self.metrics },
                Rect::new(self.metrics.x, self.metrics.y + t.px(44.), self.metrics.w / 2, t.px(44.)),
                Rect::new(
                    self.metrics.x + self.metrics.w / 2,
                    self.metrics.y + t.px(44.),
                    self.metrics.w / 2,
                    t.px(44.),
                ),
            ]
        } else {
            self.metrics.columns(3, 0)
        };
        for ((value, label), r) in cells.iter().zip(slots) {
            cx.line(
                value,
                serif(t, if self.wide { 17. } else { 18. }, Weight::Medium),
                Rect { h: t.px(28.), ..r },
                HAlign::Left,
            );
            cx.line(
                label,
                sans(t, if self.wide { 10. } else { 11. }, Weight::Regular).gray(INK2),
                Rect { y: r.y + t.px(28.), h: t.px(17.), ..r },
                HAlign::Left,
            );
        }
        chart(cx, self.chart, h, self.period, self.wide, partial, status);
        self.daily(cx, Some(h), failed);
        if self.span_picker {
            cx.fill(self.choices_rect, PAPER);
            cx.canvas.stroke_rounded_rect(self.choices_rect, 0., t.hairline as f32, INK);
            for (i, r) in self.choices_rect.columns(4, 0).iter().enumerate() {
                let active = self.period.span == SPANS[i];
                if active {
                    cx.fill(*r, INK);
                }
                cx.line(
                    LABELS[i],
                    sans(t, 12., Weight::Regular).gray(if active { PAPER } else { INK }),
                    *r,
                    HAlign::Center,
                );
            }
        }
    }
    pub fn draw_goal_only(&mut self, cx: &mut DrawCx, failed: Option<u32>) {
        self.daily(cx, None, failed);
    }
    fn daily(&mut self, cx: &mut DrawCx, h: Option<&History>, failed: Option<u32>) {
        let t = cx.theme;
        let r = self.daily;
        cx.fill(Rect { h: t.hairline, ..r }, LINE);
        let known = h.is_some_and(|h| h.provenance.health == Health::Complete);
        let secs = h.map(|h| h.totals_on(h.today()).secs);
        if self.picker {
            cx.line("Daily reading goal", serif(t, 17., Weight::Medium), Rect { h: t.px(44.), ..r }, HAlign::Left);
            self.done.draw(cx);
            self.stepper.can_less = self.goal > 0;
            self.stepper.can_more = self.goal < MAX_GOAL;
            self.stepper.draw(cx);
            let (_, slot, _) = self.stepper.parts();
            cx.line(
                "Goal",
                sans(t, 13., Weight::Regular),
                Rect::new(r.x, r.y + t.px(44.), r.w - t.px(140.), t.px(44.)),
                HAlign::Left,
            );
            let (main, sub) = if self.goal == 0 {
                ("Off".to_string(), None)
            } else if self.goal < 60 {
                (self.goal.to_string(), Some("min".to_string()))
            } else {
                (
                    format!("{} h", self.goal / 60),
                    (!self.goal.is_multiple_of(60)).then(|| format!("{} min", self.goal % 60)),
                )
            };
            if let Some(sub) = sub {
                cx.line(
                    &main,
                    sans(t, 16., Weight::SemiBold),
                    Rect { y: slot.y + t.px(4.), h: t.px(18.), ..slot },
                    HAlign::Center,
                );
                cx.line(
                    &sub,
                    sans(t, 11., Weight::Medium),
                    Rect { y: slot.y + t.px(23.), h: t.px(14.), ..slot },
                    HAlign::Center,
                );
            } else {
                cx.line(&main, sans(t, 16., Weight::SemiBold), slot, HAlign::Center);
            }
            cx.line(
                "Your current goal applies to past days and streaks.",
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect::new(r.x, r.y + t.px(88.), r.w, t.px(12.)),
                HAlign::Left,
            );
        } else {
            let heading = if self.goal == 0 {
                "Today · goal Off".into()
            } else {
                format!("{} · {} goal", if known { "Today" } else { "Recorded today" }, goal_label(self.goal))
            };
            cx.line(
                &heading,
                sans(t, 11., Weight::Regular).gray(INK2),
                Rect { h: t.px(24.), w: r.w - t.px(88.), ..r },
                HAlign::Left,
            );
            cx.line("Change goal ›", sans(t, 11., Weight::Medium), self.change_rect, HAlign::Right);
            let time = match secs {
                Some(0) if !known => "—".into(),
                Some(s) => duration(s),
                None => "—".into(),
            };
            let left = Rect::new(r.x, r.y + t.px(24.), r.w - t.px(98.), t.px(24.));
            cx.line(&time, sans(t, 12., Weight::SemiBold), left, HAlign::Left);
            if known && self.goal > 0 {
                let remaining = u64::from(self.goal).saturating_sub(mins(secs.unwrap_or(0)));
                let info =
                    if remaining == 0 { "Goal met".into() } else { format!("{} left", duration(remaining * 60)) };
                let offset = cx.text.width(&time, sans(t, 12., Weight::SemiBold)).ceil() as i32 + t.px(6.);
                cx.line(
                    &format!("· {info}"),
                    sans(t, 11., Weight::Regular).gray(INK2),
                    Rect { x: left.x + offset, w: (left.w - offset).max(0), ..left },
                    HAlign::Left,
                );
            }
            if known && self.goal > 0 {
                let bar = Rect::new(r.x, r.y + t.px(55.), r.w - t.px(98.), t.px(3.));
                cx.fill(bar, LINE);
                let w = (u128::from(mins(secs.unwrap_or(0)).min(u64::from(self.goal))) * bar.w as u128
                    / u128::from(self.goal)) as i32;
                cx.fill(Rect { w, ..bar }, INK);
            }
            let row = Rect::new(r.x, r.y + t.px(67.), r.w, t.px(24.));
            if known {
                let streak = h.unwrap().streaks(self.goal);
                let current = streak.current.to_string();
                let w = cx.text.width(&current, serif(t, 21., Weight::Medium)).ceil() as i32;
                cx.line(&current, serif(t, 21., Weight::Medium), row, HAlign::Left);
                cx.line(
                    "-day streak",
                    sans(t, 11., Weight::Regular),
                    Rect { x: row.x + w, w: row.w - w, ..row },
                    HAlign::Left,
                );
                let value = streak.longest.to_string();
                let suffix = if streak.longest == 1 { " day" } else { " days" };
                let label_style = sans(t, 11., Weight::Regular).gray(INK2);
                let value_style = sans(t, 11., Weight::SemiBold);
                let prefix_w = cx.text.width("Longest ", label_style).ceil() as i32;
                let value_w = cx.text.width(&value, value_style).ceil() as i32;
                let suffix_w = cx.text.width(suffix, label_style).ceil() as i32;
                let x = row.right() - prefix_w - value_w - suffix_w - t.px(2.);
                cx.line("Longest ", label_style, Rect { x, w: prefix_w + 1, ..row }, HAlign::Left);
                cx.line(&value, value_style, Rect { x: x + prefix_w, w: value_w + 1, ..row }, HAlign::Left);
                cx.line(
                    suffix,
                    label_style,
                    Rect { x: x + prefix_w + value_w, w: suffix_w + t.px(2.), ..row },
                    HAlign::Left,
                );
            } else {
                cx.line("— Current streak", sans(t, 11., Weight::Regular), row, HAlign::Left);
                cx.line("Longest —", sans(t, 11., Weight::Regular).gray(INK2), row, HAlign::Right);
            }
        }
        if failed.is_some() {
            let notice = Rect::new(r.x, r.y - t.px(44.), r.w, t.px(44.));
            cx.fill(notice, PAPER);
            cx.canvas.stroke_rounded_rect(notice, 0., t.hairline as f32, INK);
            cx.line(
                "Couldn’t save the goal.",
                sans(t, 11., Weight::Regular),
                Rect::new(notice.x + t.px(12.), notice.y, notice.w - t.px(68.), notice.h),
                HAlign::Left,
            );
            cx.line("Retry", sans(t, 11., Weight::SemiBold), self.retry_rect, HAlign::Center);
        }
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self, h: &History) -> serde_json::Value {
        let s = h.summary(self.period);
        serde_json::json!({"period":period_label(self.period),"span":format!("{:?}",self.period.span),"secs":s.totals.secs,"pages":s.totals.pages,"days":s.days_read,"finished":s.books_finished,"buckets":h.bars(self.period).iter().map(|b|serde_json::json!({"first":b.first.to_string(),"last":b.last.to_string(),"secs":b.secs})).collect::<Vec<_>>(),"prev":rect_json(self.prev.rect()),"next":rect_json(self.next.rect()),"selector":rect_json(self.selector_rect),"change_goal":rect_json(self.change_rect),"stepper":rect_json(self.stepper.rect()),"done":rect_json(self.done_rect),"retry":rect_json(self.retry_rect),"picker":self.picker})
    }
}
pub(super) fn stepped_goal(goal: u32, step: Step) -> u32 {
    match step {
        Step::Less if goal > MAX_GOAL => MAX_GOAL,
        Step::Less => goal.saturating_sub(1) / 15 * 15,
        Step::More if goal >= MAX_GOAL => goal,
        Step::More => (goal / 15 * 15 + 15).min(MAX_GOAL),
    }
}
pub(super) fn goal_label(goal: u32) -> String {
    if goal == 0 { "Off".into() } else { duration(u64::from(goal) * 60) }
}
pub fn period_label(p: Period) -> String {
    let (y1, m1, d1) = crate::clock::civil_from_days(p.first.0);
    let (y2, m2, d2) = crate::clock::civil_from_days(p.last.0);
    let m = |m: u8| &MONTHS[usize::from(m - 1)][..3];
    match p.span {
        Span::Week if y1 == y2 && Day::today().is_some_and(|d| d.year() == y1) => {
            format!("{d1} {} – {d2} {}", m(m1), m(m2))
        }
        Span::Week => format!("{d1} {} – {d2} {} {y2}", m(m1), m(m2)),
        Span::Month => format!("{} {y1}", MONTHS[usize::from(m1 - 1)]),
        Span::Year => y1.to_string(),
        Span::AllTime if y1 == y2 => y1.to_string(),
        Span::AllTime => format!("{y1} – {y2}"),
    }
}
fn chart(cx: &mut DrawCx, r: Rect, h: &History, p: Period, wide: bool, partial: bool, status: Option<&str>) {
    let t = cx.theme;
    let bars = h.bars(p);
    if bars.is_empty() {
        return;
    }
    let status_h = if let Some(message) = status {
        let style = sans(t, 10., Weight::Regular).leading(1.2);
        let height = cx.text.measure(message, style, Some(r.w as f32)).1.ceil() as i32;
        cx.paragraph(message, style, Rect { h: height, ..r }, HAlign::Left);
        height + t.px(4.)
    } else {
        0
    };
    let has_current =
        bars.iter().any(|b| b.secs > 0 && p.contains(h.today()) && (b.first..=b.last).contains(&h.today()));
    let caption = match p.span {
        Span::Week => "Outline: today so far",
        Span::Month => "Outline: this week so far",
        Span::Year => "Outline: this month so far",
        Span::AllTime => "Outline: this year so far",
    };
    if has_current {
        cx.line(
            caption,
            sans(t, 10., Weight::Regular).gray(INK2),
            Rect { y: r.y + status_h, h: t.px(16.), ..r },
            HAlign::Right,
        );
    }
    let max = bars.iter().map(|b| mins(b.secs)).max().unwrap_or(0).max(1);
    let top = max.div_ceil(10) * 10;
    let style = sans(t, 11., Weight::Regular).gray(INK2);
    let gutter = (cx.text.width(&top.to_string(), style).ceil() as i32 + t.px(6.)).max(t.px(24.));
    let plot =
        Rect::new(r.x + gutter, r.y + t.px(22.) + status_h, r.w - gutter, (r.h - t.px(46.) - status_h).max(t.px(20.)));
    cx.line("min", style, Rect::new(r.x, r.y + status_h, gutter, t.px(15.)), HAlign::Left);
    for n in [0, top / 2, top] {
        let y = plot.bottom() - (u128::from(n) * plot.h as u128 / u128::from(top)) as i32;
        cx.fill(Rect::new(plot.x, y, plot.w, t.hairline), LINE);
        cx.line(&n.to_string(), style, Rect::new(r.x, y - t.px(8.), gutter - t.px(4.), t.px(16.)), HAlign::Right);
    }
    let cols = plot.columns(bars.len(), 0);
    let dense = bars.len() > 7;
    let stride = if p.span == Span::Year && !wide {
        1
    } else {
        let longest = bars.iter().map(|b| cx.text.width(&bar_label(p.span, b), style).ceil() as i32).max().unwrap_or(0)
            + t.px(4.);
        ((longest * bars.len() as i32 + plot.w.max(1) - 1) / plot.w.max(1)).max(1) as usize
    };
    for (i, (b, col)) in bars.iter().zip(cols).enumerate() {
        let current = (b.first..=b.last).contains(&h.today());
        let future = b.first > h.today();
        let bw = (col.w * 55 / 100).max(1);
        let x = col.center().x - bw / 2;
        if !future {
            if b.secs > 0 {
                let bh = ((u128::from(mins(b.secs)) * plot.h as u128 / u128::from(top)) as i32).max(t.px(2.));
                let bar = Rect::new(x, plot.bottom() - bh, bw, bh);
                if current {
                    cx.canvas.stroke_rounded_rect(bar, 0., t.px_f32(1.5), INK);
                } else {
                    cx.fill(bar, INK);
                }
            } else if !partial {
                cx.fill(Rect::new(x, plot.bottom() - t.hairline, bw, t.hairline), INK);
            }
        }
        if !dense && !future {
            let value = if partial && b.secs == 0 {
                "—".into()
            } else if b.secs > 0 && mins(b.secs) == 0 {
                "<1".into()
            } else {
                mins(b.secs).to_string()
            };
            let bh = ((u128::from(mins(b.secs)) * plot.h as u128 / u128::from(top)) as i32).max(0);
            cx.line(
                &value,
                sans(t, 10., Weight::Medium),
                Rect::new(col.x, plot.bottom() - bh - t.px(16.), col.w, t.px(14.)),
                HAlign::Center,
            );
        }
        if i + 1 == bars.len() || i % stride == 0 && (stride == 1 || i + stride < bars.len()) {
            cx.line(
                &bar_label(p.span, b),
                style.weight(if current { Weight::SemiBold } else { Weight::Regular }),
                Rect::new(col.center().x - t.px(22.), plot.bottom() + t.px(5.), t.px(44.), t.px(17.)),
                HAlign::Center,
            );
        }
    }
}
fn bar_label(span: Span, b: &crate::stats::aggregate::Bar) -> String {
    let (_, m, d) = crate::clock::civil_from_days(b.first.0);
    let (_, _, end) = crate::clock::civil_from_days(b.last.0);
    match span {
        Span::Week => {
            ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][(b.first.0 - b.first.monday().0) as usize].into()
        }
        Span::Month => format!("{d}–{end}"),
        Span::Year => MONTHS[usize::from(m - 1)][..3].into(),
        Span::AllTime => b.first.year().to_string(),
    }
}
