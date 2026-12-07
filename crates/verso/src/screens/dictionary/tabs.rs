//! The lookup card's tabs, and what the online ones asked for the word shown.
//! A tab asks when it's first shown, never before, and keeps its reply until
//! the word changes; everything goes when the card does. Only the request
//! service owns network demand; showing a tab or cached reply never holds Wi-Fi.
use super::{content::plain, translate::Translate, wikipedia::Wikipedia};
use crate::{
    geom::Rect,
    gfx::StyledBlock,
    online::{Error, QUERY_LIMIT, Service, Worker, translate::Provider, wikipedia::Edition},
    platform::Waker,
    ui::{
        gesture::Gesture,
        theme::{INK2, Theme},
        widget::DrawCx,
        widget::{Press, PressEvent},
    },
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Dictionary,
    Wikipedia,
    Translate,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Dictionary, Tab::Wikipedia, Tab::Translate];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Whether a query is too long for Wikipedia, and to be edited. Not for the
/// dictionaries: names of chemicals can be this long.
pub fn too_long(query: &str) -> bool {
    query.trim().chars().count() > QUERY_LIMIT
}

/// What the online tabs look things up in.
pub struct Languages {
    pub wikipedia: Edition,
    /// The Wikipedia in the book's language, if there is one.
    pub book: Option<Edition>,
    /// What Translate translates from; None detects it. Only for this card.
    pub source: Option<&'static str>,
    /// None until the reader chooses; nothing is translated before.
    pub target: Option<&'static str>,
    /// The book's language, if it can be translated.
    pub written: Option<&'static str>,
    /// Translation backend and opaque, revocable Store credential access.
    pub provider: Provider,
    pub deepl_api_key: crate::store::credentials::TranslationAccess,
}

/// One request and what came of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Slot<T> {
    #[default]
    Unasked,
    /// The request's ID.
    Waiting(u64),
    Done(Result<T, Error>),
}

impl<T> Slot<T> {
    pub fn waiting(&self) -> bool {
        matches!(self, Slot::Waiting(_))
    }

    pub fn waits_for(&self, request: u64) -> bool {
        matches!(self, Slot::Waiting(id) if *id == request)
    }

    pub fn error(&self) -> Option<&Error> {
        if let Slot::Done(Err(e)) = self { Some(e) } else { None }
    }

    /// Keeps a finished reply only: the request behind another is cancelled.
    pub fn finished(self) -> Self {
        if matches!(self, Slot::Done(_)) { self } else { Slot::Unasked }
    }
}

/// Both online tabs' replies for one word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replies {
    wikipedia: Wikipedia,
    translate: Translate,
}

impl Replies {
    pub fn is_empty(&self) -> bool {
        self.wikipedia.is_unasked() && self.translate.is_unasked()
    }

    /// After another Wikipedia was chosen.
    pub fn forget_wikipedia(&mut self) {
        self.wikipedia = Wikipedia::default();
    }

    /// After another language to translate from or into was chosen.
    pub fn forget_translation(&mut self) {
        self.translate = Translate::default();
    }
}

pub struct Tabs {
    current: Tab,
    areas: [Rect; 3],
    presses: [Press; 3],
    languages: Languages,
    service: Arc<Service>,
    wikipedia: Worker,
    translate: Worker,
    replies: Replies,
    /// "Connecting to Wi-Fi…" was last shown for a request that waits.
    connecting: bool,
}

impl Tabs {
    pub fn new(current: Tab, service: &Arc<Service>, waker: Waker, languages: Languages) -> Self {
        Self {
            current,
            areas: [Rect::default(); 3],
            presses: std::array::from_fn(|_| Press::default()),
            languages,
            service: service.clone(),
            wikipedia: Worker::new(service.clone(), waker.clone()),
            translate: Worker::new(service.clone(), waker),
            replies: Replies::default(),
            connecting: false,
        }
    }

    /// The tab shown waits for Wi-Fi to connect.
    fn wifi_connecting(&self) -> bool {
        self.waiting() && self.service.wifi_connecting()
    }

    /// "Connecting to Wi-Fi…" shows while Wi-Fi joins a network, which can
    /// take until the timeout.
    pub fn joining(&self) -> bool {
        self.connecting && self.waiting() && self.service.wifi_joining()
    }

    #[cfg(feature = "desktop")]
    pub fn capture_targets(&self) -> Vec<[i32; 4]> {
        self.areas.iter().map(|r| [r.x, r.y, r.w, r.h]).collect()
    }
    pub fn current(&self) -> Tab {
        self.current
    }

    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.areas[0].union(&self.areas[2])
    }

    /// Shows a tab; `ask` then asks what it needs.
    pub fn show(&mut self, tab: Tab) {
        if self.current != tab {
            self.replies = self.take_replies();
        }
        self.current = tab;

        // A request on its way holds Wi-Fi too: back on the dictionaries,
        // it's cancelled and asked again if its tab shows again.
        if tab == Tab::Dictionary {
            self.replies = self.take_replies();
        }
    }

    /// Places the row (empty while it's hidden) for a query.
    pub fn place(&mut self, rect: Rect, query: &str) {
        let _ = query;
        self.areas = if rect.w < rect.h { rect.rows(3, 0) } else { rect.columns(3, 0) }.try_into().unwrap();
    }
    #[cfg(test)]
    pub fn point(&self, tab: Tab) -> crate::geom::Point {
        self.areas[tab.index()].center()
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<Tab> {
        self.presses.iter_mut().zip(self.areas).enumerate().find_map(|(i, (p, r))| {
            matches!(p.on_gesture(g, r), Some(PressEvent::Tap | PressEvent::LongPressEnd)).then_some(Tab::ALL[i])
        })
    }

    pub fn draw(&self, _cx: &mut DrawCx) {
        // The card only looks words up: the Wikipedia and Translate tabs have
        // no entry, so the row stays hidden. Their code stays for upstream.
    }

    /// Asks for the current tab's answer unless it already did.
    pub fn ask(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        match self.current {
            Tab::Wikipedia => {
                if too_long(query) {
                    self.replies.wikipedia.reject(Error::QueryTooLong);
                    return;
                }
                if let Some(request) = self.replies.wikipedia.wanted(self.languages.wikipedia, query) {
                    self.replies.wikipedia.asked(self.wikipedia.request(request));
                }
            }
            Tab::Translate => self.replies.translate.ask(&self.translate, &self.languages, query),
            Tab::Dictionary => {}
        }
    }

    /// Takes in replies; true when the tab shown has a new one.
    pub fn receive(&mut self) -> bool {
        let connecting = self.wifi_connecting();
        let mut shown = std::mem::replace(&mut self.connecting, connecting) != connecting;
        if let Some(reply) = self.wikipedia.receive()
            && self.replies.wikipedia.receive(reply)
        {
            shown |= self.current == Tab::Wikipedia;
        }
        if let Some(reply) = self.translate.receive()
            && self.replies.translate.receive(reply)
        {
            shown |= self.current == Tab::Translate;
        }
        shown
    }

    /// What Wikipedia has for the word shown.
    pub fn save_wikipedia_page(&mut self, page: usize) {
        self.replies.wikipedia.save_page(page);
    }
    pub fn back_wikipedia_view(&mut self) -> bool {
        self.wikipedia.cancel();
        self.replies.wikipedia.back_view()
    }
    pub fn show_matches(&mut self) {
        self.wikipedia.cancel();
        self.replies.wikipedia.show_matches();
    }
    pub fn wikipedia(&self) -> &Wikipedia {
        &self.replies.wikipedia
    }

    pub fn translate(&self) -> &Translate {
        &self.replies.translate
    }

    pub fn languages(&self) -> &Languages {
        &self.languages
    }

    /// Opens one of Wikipedia's matches; `ask` then asks for its article.
    /// False when it's open already.
    pub fn open_match(&mut self, index: usize) -> bool {
        let wikipedia = &mut self.replies.wikipedia;
        if wikipedia.opened() == Some(index) && wikipedia.error().is_none() {
            return false;
        }
        // Another article may be on its way.
        self.wikipedia.cancel();
        wikipedia.open(index);
        true
    }

    /// Looks words up in another Wikipedia; `ask` then asks it.
    pub fn set_edition(&mut self, edition: Edition) {
        self.languages.wikipedia = edition;
        self.wikipedia.cancel();
        self.replies.forget_wikipedia();
    }

    /// Translates from another language (None detects it); `ask` then asks.
    pub fn set_source(&mut self, source: Option<&'static str>) {
        self.languages.source = source;
        self.translate.cancel();
        self.replies.forget_translation();
    }

    /// Translates into another language; `ask` then asks.
    pub fn set_target(&mut self, target: &'static str) {
        self.languages.target = Some(target);
        self.translate.cancel();
        self.replies.forget_translation();
    }

    /// Translates with another service; `ask` then asks.
    pub fn set_provider(&mut self, provider: Provider) {
        self.languages.provider = provider;
        self.translate.cancel();
        self.replies.forget_translation();
    }

    /// Apply authoritative Settings credentials without changing this visit's
    /// source/target or starting a request. Old replies no longer own the slot.
    pub(super) fn saved_provider(
        &mut self,
        provider: Provider,
        key: crate::store::credentials::TranslationAccess,
    ) -> bool {
        if self.languages.provider == provider && self.languages.deepl_api_key == key {
            return false;
        }
        self.languages.provider = provider;
        self.languages.deepl_api_key = key;
        self.translate.cancel();
        self.replies.forget_translation();
        true
    }

    /// Translate shows, and what to translate into isn't chosen yet.
    pub fn needs_target(&self) -> bool {
        self.current == Tab::Translate && self.languages.target.is_none()
    }

    /// Translate shows, and the text is in the language to translate into.
    pub fn needs_another_language(&self) -> bool {
        self.current == Tab::Translate && self.replies.translate.needs_another_language(&self.languages)
    }

    /// Why the tab shown has no answer.
    pub fn error(&self) -> Option<&Error> {
        match self.current {
            Tab::Dictionary => None,
            Tab::Wikipedia => self.replies.wikipedia.error(),
            Tab::Translate => self.replies.translate.error(),
        }
    }

    /// Drops the tab's error, so `ask` asks again.
    pub fn retry(&mut self) {
        match self.current {
            Tab::Dictionary => {}
            Tab::Wikipedia => self.replies.wikipedia.retry(),
            Tab::Translate => self.replies.forget_translation(),
        }
    }

    /// Hands over the replies before the word changes, and cancels what's
    /// still on its way.
    pub(super) fn snapshot(&self) -> Replies {
        let replies = self.replies.clone();
        Replies { wikipedia: replies.wikipedia.finished(), translate: replies.translate.finished() }
    }
    pub fn take_replies(&mut self) -> Replies {
        self.wikipedia.cancel();
        self.translate.cancel();
        let Replies { wikipedia, translate } = std::mem::take(&mut self.replies);
        Replies { wikipedia: wikipedia.finished(), translate: translate.finished() }
    }

    pub(super) fn restore_choices(
        &mut self,
        source: Option<&'static str>,
        target: Option<&'static str>,
        edition: Edition,
        provider: Provider,
    ) {
        self.take_replies();
        self.languages.source = source;
        self.languages.target = target;
        self.languages.wikipedia = edition;
        self.languages.provider = provider;
    }
    /// Goes back to an earlier word's tab and replies.
    pub fn restore(&mut self, tab: Tab, replies: Replies) {
        self.take_replies();
        self.replies = replies;
        self.show(tab);
    }

    /// The tab shown waits for its answer.
    pub fn waiting(&self) -> bool {
        match self.current {
            Tab::Dictionary => false,
            Tab::Wikipedia => self.replies.wikipedia.waiting(),
            Tab::Translate => self.replies.translate.waiting(),
        }
    }

    /// What an online tab shows, apart from its lists. Its words can't be
    /// looked up.
    pub fn content(&self, t: &Theme) -> Vec<StyledBlock> {
        if self.connecting && self.waiting() {
            return vec![plain("Connecting to Wi-Fi…".into(), t.body, true)];
        }
        match self.current {
            Tab::Dictionary => Vec::new(),
            Tab::Wikipedia => self.replies.wikipedia.content(self.languages.wikipedia, t),
            Tab::Translate => self.replies.translate.content(&self.languages, t),
        }
    }
}

#[cfg(test)]
impl Languages {
    /// The English Wikipedia, in a book written in `book`.
    pub fn for_test(book: Option<&str>, target: Option<&'static str>) -> Self {
        let written = book.and_then(crate::online::translate::language);
        Self {
            wikipedia: Edition::ENGLISH,
            book: book.and_then(Edition::for_language),
            source: None,
            target,
            written,
            provider: Provider::Google,
            deepl_api_key: Default::default(),
        }
    }
}

#[cfg(test)]
impl Tabs {
    pub fn set_languages(&mut self, languages: Languages) {
        self.languages = languages;
    }

    /// Tabs with Wi-Fi off.
    pub fn offline(current: Tab) -> Self {
        use crate::platform::wifi::Link;
        let service =
            Service::for_test("http://127.0.0.1:9", std::time::Duration::from_secs(1), Box::new(|| Ok(Link::Off)));
        Self::new(current, &service, Waker::new(|| {}), Languages::for_test(None, None))
    }
}

pub fn message(title: &str, text: &str, t: &Theme) -> Vec<StyledBlock> {
    vec![plain(title.into(), t.button, true), plain(text.into(), t.body.gray(INK2), true)]
}
