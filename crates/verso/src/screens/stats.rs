//! Reading Statistics reuses the journal/aggregate and position FIFO owners.
//! A bounded background read publishes one coherent history/provenance snapshot;
//! independent tabs and child collections survive reload/rotation. Failed reloads
//! retain the last usable snapshot. R07 writes the exact goal through Store's
//! serialized atomic preference owner; Done only exits the editor.
mod books;
mod calendar;
mod overview;
mod pagination;
use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, TextStyle, Weight};
use crate::platform::{TextInput, Waker};
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::stats::{
    Day,
    aggregate::{History, Period, Span, mins},
    health::Health,
};
use crate::store::Store;
use crate::ui::{
    gesture::Gesture,
    layout::ReferenceViewport,
    theme::{INK, INK2, INK3, LINE, PAPER, Theme},
    widget::{DrawCx, Press, PressEvent},
};
use books::BooksTab;
use calendar::Calendar;
use overview::Overview;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Calendar,
    Books,
}
impl Tab {
    const ALL: [Self; 3] = [Self::Overview, Self::Calendar, Self::Books];
    const LABELS: [&str; 3] = ["Overview", "Calendar", "Books"];
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    snapshot: Option<Arc<History>>,
    metadata: Arc<books::Metadata>,
    pub tab: Tab,
    pub period: Period,
    pub goal_picker: bool,
    pub goal: u32,
    pub failed_goal: Option<u32>,
    pub month: Period,
    pub day: Option<Day>,
    pub day_sheet: bool,
    pub day_first: usize,
    pub grouped: bool,
    pub filter: crate::stats::aggregate::Filter,
    pub first_book: usize,
    pub book: Option<String>,
    pub book_first: usize,
}
struct Loaded {
    history: History,
    metadata: books::Metadata,
}
struct Loading {
    rx: Receiver<Loaded>,
    today: Option<Day>,
}
pub struct StatsScreen {
    store: Store,
    waker: Waker,
    history: Arc<History>,
    loading: Option<Loading>,
    next_read: Option<Option<Day>>,
    today: Option<Day>,
    restore: Option<Resume>,
    has_snapshot: bool,
    reload_failed: bool,
    failed_goal: Option<u32>,
    screen: Rect,
    body: Rect,
    close: Press,
    tabs: [Press; 3],
    tab_rects: [Rect; 3],
    tab: Tab,
    retry: Press,
    retry_rect: Rect,
    overview: Overview,
    calendar: Calendar,
    books: BooksTab,
}
impl StatsScreen {
    pub fn new(t: &Theme, screen: Rect, store: Store, waker: Waker) -> Self {
        Self::open(t, screen, store, waker, None)
    }
    pub fn resume(t: &Theme, screen: Rect, store: Store, waker: Waker, r: &Resume) -> Self {
        Self::open(t, screen, store, waker, Some(r.clone()))
    }
    fn open(t: &Theme, screen: Rect, store: Store, waker: Waker, restore: Option<Resume>) -> Self {
        let today = Day::today();
        let history = History::new(Vec::new(), Default::default(), today);
        let settings = store.settings();
        let mut s = Self {
            overview: Overview::new(t, history.period(Span::Week), settings.daily_reading_goal_mins),
            calendar: Calendar::new(history.period(Span::Month), settings.stats_group_by_book),
            books: BooksTab::new(),
            store,
            waker,
            history: Arc::new(history),
            loading: None,
            next_read: None,
            today,
            restore,
            has_snapshot: false,
            reload_failed: false,
            failed_goal: None,
            screen,
            body: Rect::default(),
            close: Press::default(),
            tabs: Default::default(),
            tab_rects: [Rect::default(); 3],
            tab: Tab::Overview,
            retry: Press::default(),
            retry_rect: Rect::default(),
        };
        s.place(t);
        if let Some(r) = s.restore.take() {
            if let Some(history) = r.snapshot {
                s.has_snapshot = history.provenance.usable();
                s.history = history;
            }
            s.books.metadata = r.metadata;
            s.tab = r.tab;
            s.overview.period = r.period;
            s.overview.picker = r.goal_picker;
            s.overview.goal = r.goal;
            s.failed_goal = r.failed_goal;
            s.calendar.month = r.month;
            s.calendar.selected = r.day;
            s.calendar.detail = r.day_sheet;
            s.calendar.grouped = r.grouped;
            s.calendar.anchor = Some(r.day_first);
            s.books.filter = r.filter;
            s.books.selected = r.book;
            s.books.anchor = Some(r.first_book);
            s.books.detail_anchor = Some(r.book_first);
        }
        s.start_loading(today);
        s
    }
    fn theme(&self, base: &Theme) -> Theme {
        stats_theme(base, self.screen)
    }
    fn place(&mut self, base: &Theme) {
        let t = self.theme(base);
        let v = ReferenceViewport::new(self.screen);
        let wide = self.screen.w > self.screen.h;
        self.body = if wide { v.rect(15., 44., 384., 315.) } else { v.rect(15., 44., 330., 391.) };
        self.tab_rects = if wide {
            [v.rect(414., 114., 66., 44.), v.rect(414., 158., 66., 44.), v.rect(414., 202., 66., 44.)]
        } else {
            [v.rect(64., 435., 86., 44.), v.rect(150., 435., 78., 44.), v.rect(228., 435., 68., 44.)]
        };
        self.retry_rect = v.rect(if wide { 392. } else { 272. }, 0., 44., 44.);
        self.overview.place(&t, self.body, self.screen);
    }
    fn start_loading(&mut self, today: Option<Day>) {
        if self.loading.is_some() {
            self.next_read = Some(today);
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (store, waker) = (self.store.clone(), self.waker.clone());
        match std::thread::Builder::new().name("verso-stats".into()).spawn(move || {
            let history = History::load(&store.root(), today);
            let metadata = books::Metadata::load(&store);
            if tx.send(Loaded { history, metadata }).is_ok() {
                waker.wake();
            }
        }) {
            Ok(_) => self.loading = Some(Loading { rx, today }),
            Err(e) => {
                log::error!("reading history worker: {e}");
                self.reload_failed = true;
            }
        }
    }
    fn poll(&mut self, base: &Theme, block: bool) -> bool {
        let Some(l) = &self.loading else { return false };
        let received = if block { l.rx.recv().map_err(|_| TryRecvError::Disconnected) } else { l.rx.try_recv() };
        match received {
            Ok(loaded) => {
                let l = self.loading.take().unwrap();
                if let Some(today) = self.next_read.take() {
                    self.start_loading(today);
                    return true;
                }
                if loaded.history.provenance.health != Health::Complete && self.has_snapshot {
                    self.reload_failed = true;
                    return true;
                }
                self.reload_failed = false;
                let current = self.history.period(self.overview.period.span);
                let current_month = self.history.period(Span::Month);
                if self.today != l.today {
                    if self.overview.period == current {
                        self.overview.period = loaded.history.period(self.overview.period.span);
                    }
                    if self.calendar.month == current_month && self.calendar.month != loaded.history.period(Span::Month)
                    {
                        self.calendar.month = loaded.history.period(Span::Month);
                        self.calendar.selected = None;
                    }
                }
                self.today = l.today;
                self.has_snapshot = loaded.history.provenance.usable();
                self.history = Arc::new(loaded.history);
                self.books.metadata = Arc::new(loaded.metadata);

                self.books.reconcile(&self.history);
                let t = self.theme(base);
                self.calendar.layout(&t, self.body, self.screen, &self.history);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.loading = None;
                self.reload_failed = true;
                if let Some(today) = self.next_read.take() {
                    self.start_loading(today);
                }
                true
            }
        }
    }
    fn status(&self) -> Option<&'static str> {
        if !self.history.provenance.clock_set {
            return Some("Set the device date to view dated history.");
        }
        if self.loading.is_some() {
            return Some(if self.has_snapshot {
                "Updating · showing earlier figures"
            } else {
                "Loading reading history…"
            });
        }
        if self.reload_failed {
            return Some(if self.has_snapshot {
                "Reading history unavailable · showing earlier figures"
            } else {
                "Reading history unavailable."
            });
        }
        match self.history.provenance.health {
            Health::Complete => None,
            Health::Partial => Some("History incomplete · totals may be low"),
            Health::Unverified => Some("Reading history not yet verified."),
            Health::Unavailable => Some("Reading history unavailable."),
        }
    }
    fn usable(&self) -> bool {
        self.has_snapshot && self.history.provenance.clock_set
    }
    fn save_goal(&mut self, goal: u32) {
        self.overview.goal = goal;
        self.failed_goal = match self.store.update_settings(|s| s.daily_reading_goal_mins = goal) {
            Ok(_) => None,
            Err(e) => {
                log::error!("saving reading goal: {e:#}");
                Some(goal)
            }
        };
    }
    fn active_pages(&mut self) -> Option<&mut pagination::Pages> {
        match self.tab {
            Tab::Books => {
                Some(if self.books.selected.is_some() { &mut self.books.detail_pages } else { &mut self.books.pages })
            }
            Tab::Calendar if self.calendar.detail => Some(&mut self.calendar.pages),
            _ => None,
        }
    }
    fn saved(&self) -> Resume {
        Resume {
            snapshot: self.has_snapshot.then(|| self.history.clone()),
            metadata: self.books.metadata.clone(),
            tab: self.tab,
            period: self.overview.period,
            goal_picker: self.overview.picker,
            goal: self.overview.goal,
            failed_goal: self.failed_goal,
            month: self.calendar.month,
            day: self.calendar.selected,
            day_sheet: self.calendar.detail,
            day_first: self.calendar.anchor.unwrap_or_else(|| self.calendar.pages.first()),
            grouped: self.calendar.grouped,
            filter: self.books.filter,
            first_book: self.books.anchor.unwrap_or_else(|| self.books.pages.first()),
            book: self.books.selected.clone(),
            book_first: self.books.detail_anchor.unwrap_or_else(|| self.books.detail_pages.first()),
        }
    }
}
impl Screen for StatsScreen {
    fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            std::mem::discriminant(&self.tab),
            &self.books.selected,
            self.calendar.detail,
            self.calendar.pages.notice_context(),
            self.books.pages.notice_context(),
            self.books.detail_pages.notice_context(),
        ))
    }

    fn allows_top_drawer(&self) -> bool {
        true
    }
    fn can_auto_turn(&self) -> bool {
        true
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        state.in_stats = Some(self.restore.clone().unwrap_or_else(|| self.saved()));
    }
    fn draw(&mut self, base: &mut DrawCx) {
        let t = self.theme(base.theme);
        let mut hints = Vec::new();
        let mut cx = DrawCx::new(base.canvas, base.text, base.icons, &t, &mut hints);
        (|| {
            let v = ReferenceViewport::new(self.screen);
            let wide = self.screen.w > self.screen.h;
            let nested = self.usable()
                && match self.tab {
                    Tab::Calendar => self.calendar.detail,
                    Tab::Books => self.books.selected.is_some(),
                    Tab::Overview => false,
                };
            let start = if nested { 56. } else { 15. };
            cx.line("Statistics", serif(&t, 20., Weight::SemiBold), v.rect(start, 0., 270. - start, 44.), HAlign::Left);
            cx.fill(v.rect(0., 43., if wide { 480. } else { 360. }, 1.), LINE);
            let close = v.rect(if wide { 436. } else { 316. }, 0., 44., 44.);
            cx.icon(Icon::Close, close, t.px(18.), INK);
            for (i, r) in self.tab_rects.iter().enumerate() {
                let selected = self.tab == Tab::ALL[i];
                cx.line(
                    Tab::LABELS[i],
                    sans(&t, if wide { 10. } else { 12. }, if selected { Weight::SemiBold } else { Weight::Regular })
                        .gray(if selected { INK } else { INK2 }),
                    *r,
                    HAlign::Center,
                );
                if selected {
                    let underline_width = if wide {
                        0
                    } else {
                        cx.text.width(Tab::LABELS[i], sans(&t, 12., Weight::SemiBold)).ceil() as i32
                    };
                    cx.fill(
                        if wide {
                            Rect::new(r.right() - t.px(2.), r.center().y - t.px(12.), t.px(2.), t.px(24.))
                        } else {
                            Rect::new(
                                r.center().x - underline_width / 2,
                                r.bottom() - t.px(6.),
                                underline_width,
                                t.px(2.),
                            )
                        },
                        INK,
                    );
                }
            }
            let status = self.status();
            let mut area = self.body;
            if let Some(message) = status.filter(|_| {
                !(self.usable() && (self.tab == Tab::Overview || self.tab == Tab::Calendar && !self.calendar.detail))
            }) {
                let h = if self.usable() { t.px(18.) } else { t.px(44.) };
                cx.line(
                    message,
                    sans(&t, 10., Weight::Regular).gray(INK2),
                    Rect { h, w: area.w - if self.reload_failed { t.px(50.) } else { 0 }, ..area },
                    HAlign::Left,
                );
                area.y += h;
                area.h -= h;
            }
            if self.reload_failed || self.history.provenance.health == Health::Unavailable {
                cx.line("Retry", sans(&t, 11., Weight::SemiBold), self.retry_rect, HAlign::Center);
            }
            if !self.usable() {
                if self.tab == Tab::Overview {
                    self.overview.draw_goal_only(&mut cx, self.failed_goal);
                }
                return;
            }
            match self.tab {
                Tab::Overview => {
                    self.overview.place(&t, area, self.screen);
                    self.overview.draw(&mut cx, &self.history, self.failed_goal, status);
                }
                Tab::Calendar => {
                    self.calendar.draw(&mut cx, area, self.screen, &self.history, self.overview.goal, status)
                }
                Tab::Books => self.books.draw(&mut cx, area, self.screen, &self.history),
            }
        })();
        for hint in hints {
            base.hint(hint.rect, hint.mode);
        }
    }
    fn on_gesture(&mut self, g: Gesture, base: &mut EventCx) -> Action {
        base.redraw();
        let t = self.theme(base.theme);
        let mut cx = EventCx {
            theme: &t,
            screen: base.screen,
            now: base.now,
            toast: base.toast,
            forced: base.forced,
            needs_redraw: base.needs_redraw,
            swipe: base.swipe,
            battery: base.battery,
            dark: base.dark,
        };
        let mode = self.store.settings().pagination_swipe;
        let screen = self.screen;
        // An expanded bar/keyboard consumes outside dismissal before root/tab/Back.
        if let Some(p) = self.active_pages()
            && p.active()
        {
            p.gesture(&g, screen, mode, &mut cx);
            return Action::None;
        }
        let v = ReferenceViewport::new(screen);
        let close = v.rect(if screen.w > screen.h { 436. } else { 316. }, 0., 44., 44.);
        if self.close.on_gesture(&g, close) == Some(PressEvent::Tap) {
            return Action::Pop;
        }
        for i in 0..3 {
            if self.tabs[i].on_gesture(&g, self.tab_rects[i]) == Some(PressEvent::Tap) {
                self.tab = Tab::ALL[i];
                return Action::None;
            }
        }
        if (self.reload_failed || self.history.provenance.health == Health::Unavailable)
            && self.retry.on_gesture(&g, self.retry_rect) == Some(PressEvent::Tap)
        {
            self.start_loading(Day::today());
            return Action::None;
        }
        if self.tab == Tab::Overview {
            if let Some(goal) = self.overview.gesture(&g, &self.history, self.failed_goal) {
                self.save_goal(goal);
            }
        } else if self.usable() {
            match self.tab {
                Tab::Calendar => {
                    if let Some(grouped) = self.calendar.gesture(&g, screen, &self.history, mode, &mut cx)
                        && let Err(e) = self.store.update_settings(|s| s.stats_group_by_book = grouped)
                    {
                        self.calendar.grouped = self.store.settings().stats_group_by_book;
                        log::warn!("group by book: {e}");
                        cx.toast("Couldn't save the setting", None);
                    }
                }
                Tab::Books => self.books.gesture(&g, screen, &self.history, mode, &mut cx),
                _ => {}
            }
        }
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if let Some(p) = self.active_pages()
            && p.active()
        {
            p.text(input, cx);
            return true;
        }
        if *input == TextInput::Dismiss {
            let consumed = match self.tab {
                Tab::Overview => self.overview.dismiss(),
                Tab::Calendar if self.calendar.detail => {
                    self.calendar.detail = false;
                    true
                }
                Tab::Books if self.books.selected.is_some() => {
                    self.books.selected = None;
                    true
                }
                _ => false,
            };
            if consumed {
                cx.redraw();
            }
            return consumed;
        }
        false
    }
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if let Some(p) = self.active_pages() {
            p.key(key);
            cx.redraw();
        }
        Action::None
    }
    fn deadline(&self) -> Option<Instant> {
        [self.books.pages.deadline(), self.books.detail_pages.deadline(), self.calendar.pages.deadline()]
            .into_iter()
            .flatten()
            .min()
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.books.pages.tick(cx.now) | self.books.detail_pages.tick(cx.now) | self.calendar.pages.tick(cx.now) {
            cx.redraw();
        }
        Action::None
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        if self.poll(cx.theme, false) {
            cx.redraw();
        }
    }
    fn busy(&self) -> bool {
        self.loading.is_some()
    }
    fn on_wake(&mut self, _now: Instant) {
        if Day::today() != self.today {
            self.start_loading(Day::today());
        }
    }
    fn on_return(&mut self, cx: &mut EventCx) {
        self.poll(cx.theme, false);
        if self.failed_goal.is_none() {
            self.overview.goal = self.store.settings().daily_reading_goal_mins;
        }
        self.start_loading(Day::today());
        cx.redraw();
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"screen":"Statistics","tab":format!("{:?}",self.tab),"status":self.status(),"health":format!("{:?}",self.history.provenance.health),"issues":self.history.provenance.issues,"snapshot_at":self.history.provenance.loaded_at.duration_since(std::time::UNIX_EPOCH).ok().map(|d|d.as_secs()),"empty":self.history.is_empty(),"goal":self.overview.goal,"goal_failed":self.failed_goal,"overview":self.overview.capture(&self.history),"calendar":self.calendar.capture(&self.history),"books":self.books.capture(&self.history)})
    }
}
fn stats_theme(base: &Theme, screen: Rect) -> Theme {
    let mut t = base.with_reference(ReferenceViewport::new(screen));
    t.body = serif(&t, 14., Weight::Medium);
    t.small = sans(&t, 11., Weight::Regular);
    t.caption = sans(&t, 10., Weight::Regular);
    t.heading = serif(&t, 20., Weight::SemiBold);
    t
}
fn serif(t: &Theme, size: f32, weight: Weight) -> TextStyle {
    TextStyle::new(t.px_f32(size), weight, if weight == Weight::Medium { Family::SerifMedium } else { Family::Serif })
}
fn sans(t: &Theme, size: f32, weight: Weight) -> TextStyle {
    TextStyle::new(t.px_f32(size), weight, Family::Sans)
}
#[cfg(feature = "desktop")]
fn rect_json(r: Rect) -> [i32; 4] {
    [r.x, r.y, r.w, r.h]
}
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `6 h 12 min`, `45 min`, `< 1 min`, `0 min`.
fn duration(secs: u64) -> String {
    let mins = mins(secs);
    match (mins / 60, mins % 60) {
        _ if secs == 0 => "0 min".into(),
        (0, 0) => "< 1 min".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Home's card: `< 1 min`, `38 min`, `4h 10m`, `2h`.
pub fn short_duration(secs: u64) -> String {
    let mins = mins(secs);
    match (mins / 60, mins % 60) {
        (0, 0) if secs > 0 => "< 1 min".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// `11,020`.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn pages(n: u64) -> String {
    if n == 1 { "1 page".into() } else { format!("{} pages", grouped(n)) }
}

/// `29 Nov 2026`.
pub fn long_date(day: Day) -> String {
    let (y, m, d) = crate::clock::civil_from_days(day.0);
    format!("{d} {} {y}", &MONTHS[usize::from(m - 1)][..3])
}

#[cfg(test)]
pub(super) fn fit_samples(
    base: &Theme,
    screen: Rect,
    _text: &mut crate::gfx::TextRenderer,
) -> Vec<crate::ui::fit::Parts> {
    let t = stats_theme(base, screen);
    let v = ReferenceViewport::new(screen);
    let panel =
        v.rect(0., 0., if screen.w > screen.h { 480. } else { 360. }, if screen.w > screen.h { 360. } else { 480. });
    vec![
        crate::ui::fit::Parts::new("Statistics frozen shell", panel, [v.rect(316., 0., 44., 44.)])
            .dense(t.px(36.))
            .reference(0., 0., 36.),
    ]
}
#[cfg(test)]
mod tests;

fn child_back(cx: &mut DrawCx, r: Rect, area: Rect, label: &str) {
    let t = cx.theme;
    cx.icon(Icon::ArrowLeft, r, t.px(18.), INK);
    cx.line(label, sans(t, 12., Weight::Medium), Rect { w: t.px(85.), h: t.px(44.), ..area }, HAlign::Left);
}
fn compact_date(day: Day) -> String {
    let weekday = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][(day.0 - day.monday().0) as usize];
    let (_, m, d) = crate::clock::civil_from_days(day.0);
    format!("{weekday}, {d} {}", &MONTHS[usize::from(m - 1)][..3])
}
fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
