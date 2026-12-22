//! Laying out and drawing the card: `draw`, `draw_header`,
//! `draw_switcher`, `draw_wikipedia_row`, `draw_translate_row`,
//! `paginate`, `resolve_word`, the idle pagination `on_idle`, `busy`,
//! `paginating`, and the switcher's `title` and `status`.
use super::*;
use content::content;

impl Lookup {
    /// Saving a selected passage reuses the query header's existing allocation.
    pub(crate) fn draw_processing(&self, cx: &mut DrawCx, message: &str) {
        let area = Rect { w: self.heading.w - cx.theme.px(44.), ..self.heading };
        cx.fill(area, PAPER);
        crate::ui::widgets::feedback::processing(cx, message, area, false);
    }

    /// The name, plus its source when another dictionary has the same name.
    pub(super) fn title(&self, d: &Dictionary) -> String {
        if self.catalog.iter().filter(|o| o.name == d.name).count() > 1 {
            let source = self.sources.get(d.source).map_or_else(String::new, Source::label);
            format!("{} · {}", crate::gfx::isolate_bidi(&d.name), crate::gfx::isolate_bidi(&source))
        } else {
            d.name.clone()
        }
    }
    pub fn busy(&self) -> bool {
        if self.keyboard.visible {
            return false;
        }
        // "Connecting to Wi-Fi…" is settled enough for a screenshot.
        let online = self.tabs.waiting() && !self.tabs.joining();
        let waiting = if self.on_dictionary() { !self.complete || self.pending } else { online };
        let laid_out = self.pages.is_some() || self.layout_error.is_some() || self.list.is_some();
        // Nothing is laid out under a picker.
        waiting || !laid_out && !self.picking() || self.paginating()
    }
    pub fn paginating(&self) -> bool {
        self.pages.as_ref().is_some_and(|p| !p.is_complete())
    }
    /// One bounded piece per idle turn, after the visible page was presented.
    pub fn on_idle(&mut self, text: &mut TextRenderer) -> bool {
        let Some(pages) = self.pages.as_mut().filter(|p| !p.is_complete()) else { return false };
        let had_next = self.pager.page + 1 < pages.pages().len();
        let started = std::time::Instant::now();
        let step = text.paginate_styled_step(pages);
        self.layout_timing.1 += started.elapsed();
        if let Err(e) = step {
            self.layout_error = Some(format!("Couldn't lay out this text: {e}"));
            self.pages = None;
            self.pager.set(0, 1);
            self.pager.incomplete = false;
            return true;
        }
        self.pager.set(self.pager.page, pages.pages().len());
        self.pager.incomplete = !pages.is_complete();
        if pages.is_complete() {
            log::debug!(
                "dictionary pagination complete: {} pages, {} pieces, layout {:?}, wall {:?}",
                pages.pages().len(),
                pages.paragraphs().len(),
                self.layout_timing.1,
                self.layout_timing.0.elapsed()
            );
        }
        pages.is_complete() || !had_next && self.pager.page + 1 < pages.pages().len()
    }
    /// The switcher's counter ("2 / 13"), with a quiet suffix while the
    /// search is still running.
    pub(super) fn status(&self) -> String {
        let n = self.matches.len();
        let mut parts = Vec::new();
        match self.matches.iter().position(|m| Some(&m.dictionary) == self.selected.as_ref()) {
            Some(i) => parts.push(format!("{} / {n}", i + 1)),
            None if n > 0 || self.complete => parts.push(format!("{n} found")),
            None => {}
        }
        if !self.complete {
            parts.push(if self.preparing.is_some() { "Preparing…" } else { "Searching…" }.to_owned());
        }
        parts.join(" · ")
    }
    /// Finds the pressed word on the page drawn last, and looks it up if the
    /// finger already lifted; true when it looked one up.
    fn resolve_word(&mut self, cx: &mut DrawCx) -> bool {
        let Some(press) = &mut self.word_press else { return false };
        if press.hit.is_none() {
            press.hit = Some(self.pages.as_mut().and_then(|pages| {
                cx.text.hit_test_styled_page(pages, self.pager.page, self.body, press.at, cx.theme.mm(2.0))
            }));
        }
        if press.released {
            let hit = press.hit.take().flatten();
            self.word_press = None;
            if let Some(hit) = hit {
                self.look_up_word(hit.query, hit.context);
                return true;
            }
        }
        false
    }
    /// The query (or "Look up word" while typing), then ⤢ and ×. Deeper in
    /// a chain: ← first, and the previous word beside the query.
    fn draw_header(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let label = if self.keyboard.visible {
            match self.tabs.current() {
                Tab::Dictionary => "Edit query",
                Tab::Wikipedia => "Edit query",
                Tab::Translate => "Edit query",
            }
            .to_owned()
        } else if self.picker.is_some() {
            if self.picker.as_ref().unwrap().sets { "Dictionary set" } else { "Dictionaries" }.to_owned()
        } else if let Some((choosing, _)) = &self.chooser {
            match choosing {
                Choosing::Edition(_) => "Wikipedia edition",
                Choosing::Source(_) => "Source language",
                Choosing::Target(_) => "Target language",
                Choosing::Provider => "Translation provider",
            }
            .to_owned()
        } else if self.tabs.current() == Tab::Translate {
            "Translation".to_owned()
        } else if self.on_wikipedia() {
            one_line(self.tabs.wikipedia().article_title().unwrap_or(&self.query))
        } else {
            one_line(self.shown_query())
        };
        let r = self.heading;
        let edit = !self.keyboard.visible && !self.picking();
        let title = Rect { w: r.w - if edit { t.px(44.) } else { t.px(16.) }, ..r };
        let style = if self.picking() { t.dictionary_headword.size(t.px_f32(17.)) } else { t.dictionary_headword };
        let pressed = edit && self.heading_press.is_down();
        if pressed {
            cx.fill(r, INK_FILL);
            cx.hint(r, RefreshMode::Fast);
        }
        let ink = if pressed { PAPER } else { INK };
        self.header_pronunciation = None;
        if self.on_dictionary()
            && edit
            && let State::Definition { entries, .. } = &self.state
            && let Some(entry) = entries.first()
            && content::same_query(&entry.headword, &self.query)
            && let Some(block) = entry.blocks.first()
            && let Some(span) = block.spans.first()
            && span.start == 0
            && span.style.contains(Style::PHONETIC)
            && let Some(pronunciation) = block.text.get(..span.end as usize)
        {
            let secondary = t.small.size(t.px_f32(12.));
            let width = cx.text.width(&label, style).ceil() as i32;
            let available = title.w - width - t.px(8.);
            if cx.text.width(pronunciation, secondary) <= available as f32 {
                cx.line(
                    pronunciation,
                    secondary.gray(if pressed { PAPER } else { INK2 }),
                    Rect::new(title.x + width + t.px(8.), title.y + t.px(6.), available, title.h),
                    HAlign::Left,
                );
                self.header_pronunciation = Some(pronunciation.into());
            }
        }
        cx.line(
            &label,
            style.gray(ink),
            if edit { Rect { y: title.y + t.px(6.), ..title } } else { title },
            HAlign::Left,
        );

        if edit {
            cx.icon(Icon::Pencil, Rect::new(r.right() - t.px(44.), r.y, t.px(44.), r.h), t.px(16.), ink);
        }
        self.close.draw(cx);
        if !self.back.rect().is_empty() {
            self.back.draw(cx);
        }
        if !self.expand.rect().is_empty() {
            self.expand.draw(cx);
        }
    }
    fn draw_switcher(&mut self, cx: &mut DrawCx, status: &str) {
        let style = cx.theme.text(crate::ui::theme::TypeRole::Secondary).size(cx.theme.px_f32(11.)).tabular_numbers();
        // Reserve the largest current value for this count, not the selected
        // match's narrower spelling. Arrows remain independent 44px targets.
        let max = self.matches.len();
        let width =
            cx.theme.px(40.).max(cx.text.width(&format!("{max} / {max}"), style).ceil() as i32 + cx.theme.px(6.));
        if self.match_counter_width != width {
            self.match_counter_width = width;
            self.place(cx.theme);
        }
        let index = self.matches.iter().position(|m| Some(&m.dictionary) == self.selected.as_ref());
        self.previous.enabled = index.is_some_and(|i| i > 0);
        self.next.enabled = index.is_some_and(|i| i + 1 < self.matches.len());
        let visual = |r: Rect| Rect { y: r.y - cx.theme.px(6.), ..r };
        self.previous.draw_in(cx, visual(self.previous.rect()));
        self.next.draw_in(cx, visual(self.next.rect()));
        let name = self
            .catalog
            .iter()
            .find(|d| Some(&d.id) == self.selected.as_ref())
            .map_or_else(|| "Dictionaries".into(), |d| self.title(d));
        self.switcher.draw(
            cx,
            &name,
            if self.complete {
                ""
            } else if self.preparing.is_some() {
                "Preparing…"
            } else {
                "Searching…"
            },
        );
        let _ = status;
        let counter =
            index.map_or_else(|| self.matches.len().to_string(), |i| format!("{} / {}", i + 1, self.matches.len()));
        cx.line(&counter, style, Rect { y: self.hit_count.y - cx.theme.px(6.), ..self.hit_count }, HAlign::Center);
    }
    fn draw_wikipedia_row(&self, cx: &mut DrawCx) {
        let found = self.tabs.wikipedia();
        self.other_matches.draw_action(cx, "Other matches");
        if let Some(hits) = found.listing() {
            let style = cx.theme.small.gray(INK2);
            let count = format!("{} {}", hits.len(), if hits.len() == 1 { "result" } else { "results" });
            cx.line(&count, style, self.hit_count, HAlign::Right);
        }
        self.edition.draw(cx, self.tabs.languages().wikipedia.name(), "");
    }
    fn draw_translate_row(&self, cx: &mut DrawCx) {
        let languages = self.tabs.languages();
        let source = self.tabs.translate().source_code(languages);
        let target = languages.target.map_or_else(|| "Choose".into(), translate::display_code);
        let provider = self.tabs.translate().answered_provider().unwrap_or(languages.provider);
        self.source.draw_labeled(cx, "From", &source);
        self.target.draw_labeled(cx, "To", &target);
        self.service.draw_labeled(cx, "Provider", provider.short_name());
    }
    /// Lays out the first page. A definition that fits one page uses the
    /// pager's row too; a longer one gives that row back to the pager,
    /// re-breaking the lines already shaped.
    fn paginate(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        if let Some(pages) = &self.pages {
            let want = if self.paged { self.body_paged } else { self.body_full };
            if pages.size() != (want.w, want.h) {
                // The card changed size (expanded, collapsed, or typing).
                self.restore_origin = self.content_origin();
                self.navigation.cancel();
                self.pages = None;
            }
        }
        if self.pages.is_some() || self.layout_error.is_some() || self.list.is_some() {
            return;
        }
        let started = std::time::Instant::now();
        // After Back, lay out as far as the page that was showing.
        let waiting = if self.on_dictionary() { self.pending } else { self.tabs.waiting() };
        let mut target = if waiting { 0 } else { self.restore_page.take().unwrap_or(0) };
        let (mut result, bytes);
        {
            let blocks = if self.on_dictionary() {
                content(&self.state, self.pending, too_long(&self.query), &self.warnings, self.forms_hint(), t)
            } else {
                self.tabs.content(t)
            };
            let mut blocks: Vec<StyledBlock> = if self.on_dictionary() {
                blocks.into_iter().filter(|b| !matches!(b,StyledBlock::Paragraph(p) if content::same_query(&p.text,self.shown_query()) && p.base.size==t.dictionary_headword.size)).collect()
            } else if self.on_wikipedia() {
                blocks.into_iter().filter(|b| !matches!(b,StyledBlock::Paragraph(p) if content::same_query(&p.text,self.tabs.wikipedia().article_title().unwrap_or(&self.query)) && p.base.size==t.dictionary_headword.size)).collect()
            } else {
                blocks
            };
            if let Some(pronunciation) = &self.header_pronunciation {
                for block in &mut blocks {
                    if let StyledBlock::Paragraph(p) = block
                        && p.text.starts_with(pronunciation)
                        && p.spans.first().is_some_and(|s| s.bytes.start == 0 && s.style.contains(SpanStyle::PHONETIC))
                    {
                        let remaining = p.text[pronunciation.len()..].trim_start();
                        let removed = p.text.len() - remaining.len();
                        p.text = remaining.into();
                        p.spans = p
                            .spans
                            .iter()
                            .filter_map(|s| {
                                let bytes = s.bytes.start.saturating_sub(removed)..s.bytes.end.saturating_sub(removed);
                                (!bytes.is_empty()).then_some(StyledSpan { bytes, style: s.style })
                            })
                            .collect();
                        break;
                    }
                }
            }
            let tab = self.tabs.current();
            let valid = if self.on_dictionary() {
                !self.pending && matches!(self.state, State::Definition { .. })
            } else if tab == Tab::Translate {
                self.tabs.translate().answered_provider().is_some() && !self.tabs.waiting()
            } else {
                self.tabs.wikipedia().opened().is_some() && !self.tabs.waiting() && self.tabs.error().is_none()
            };
            if valid {
                let label = match tab {
                    Tab::Dictionary => self
                        .catalog
                        .iter()
                        .find(|d| Some(&d.id) == self.selected.as_ref())
                        .map_or_else(|| "Dictionary".into(), |d| self.title(d)),
                    Tab::Wikipedia => format!("{} Wikipedia", self.tabs.languages().wikipedia.name()),
                    Tab::Translate => {
                        let l = self.tabs.languages();
                        format!(
                            "{} → {} · {}",
                            self.tabs.translate().source_label(l),
                            l.target.map_or("Choose", language_name),
                            self.tabs.translate().answered_provider().unwrap_or(l.provider).short_name()
                        )
                    }
                };
                self.previous_content = Some((tab, blocks.clone(), label));
            } else if waiting
                && let Some((old_tab, previous, label)) = &self.previous_content
                && *old_tab == tab
            {
                blocks.push(content::plain(format!("Previous result · {label}"), t.small.gray(INK2), true));
                blocks.push(StyledBlock::Gap(t.px_f32(8.)));
                blocks.extend(previous.iter().cloned().map(|mut b| {
                    if let StyledBlock::Paragraph(p) = &mut b {
                        p.inert = true;
                    }
                    b
                }));
            }
            bytes =
                blocks.iter().map(|b| if let StyledBlock::Paragraph(p) = b { p.text.len() } else { 0 }).sum::<usize>();
            let (full, paged_h) = (self.body_full, self.body_paged.h);
            // The pager row is worth it only if a few lines stay beside it.
            let roomy = paged_h >= 3 * t.dictionary_body.line_height().ceil() as i32;
            result = StyledPagination::new(blocks, full.w, full.h).and_then(|mut pages| {
                cx.text.paginate_styled_until(&mut pages, 1)?;
                let paged = !(pages.is_complete() && pages.pages().len() <= 1);
                if paged && roomy {
                    pages.repage(paged_h)?;
                    cx.text.paginate_styled_until(&mut pages, 1)?;
                }
                cx.text.paginate_styled_until(&mut pages, target + 1)?;
                if !waiting && let Some(origin) = self.restore_origin.take() {
                    while Self::origin_page(&pages, origin).is_none() && !pages.is_complete() {
                        cx.text.paginate_styled_step(&mut pages)?;
                    }
                    if let Some(page) = Self::origin_page(&pages, origin) {
                        target = page;
                    }
                }
                Ok((pages, paged))
            });
            // Otherwise pages turn by swipe alone.
            if let Ok((_, paged)) = &mut result {
                *paged &= roomy;
            }
        }
        match result {
            Ok((pages, paged)) => {
                self.paged = paged;
                let count = pages.pages().len();
                self.pager.set(target.min(count.saturating_sub(1)), count);
                self.pager.incomplete = !pages.is_complete();
                self.text_height = pages.pages().first().map(|p| p.height.ceil() as i32);
                self.pages = Some(pages);
            }
            Err(e) => {
                self.layout_error = Some(format!("Couldn't lay out this text: {e}"));
                self.paged = false;
                self.pager.set(0, 1);
                self.pager.incomplete = false;
            }
        }
        self.place(t);
        self.layout_timing = (started, started.elapsed());
        log::debug!(
            "dictionary first page pagination: {:?}, {bytes} text bytes, {} pages, complete {}",
            self.layout_timing.1,
            self.pages.as_ref().map_or(0, |p| p.pages().len()),
            self.pages.as_ref().is_some_and(StyledPagination::is_complete)
        );
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        let theme = self.reference_theme(cx.theme);
        let mut hints = vec![];
        self.draw_local(&mut DrawCx::new(cx.canvas, cx.text, cx.icons, &theme, &mut hints));
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    fn draw_local(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        self.place(t);
        // On the page the finger touched, before a reply replaces it.
        if self.resolve_word(cx) {
            self.place(t);
        }
        if self.keyboard.visible {
            let editor = self.editor_bounds(t);
            cx.fill(editor, PAPER);
            cx.hline(editor.y, editor.x, editor.right(), t.hairline, LINE);
            cx.line(
                "Edit query",
                t.text(crate::ui::theme::TypeRole::Label).size(t.px_f32(12.)),
                self.heading,
                HAlign::Left,
            );
            self.back.draw(cx);
            self.close.draw(cx);
            let field = self.field.rect();
            cx.canvas.stroke_rounded_rect(field, 0., t.px(1.).max(1) as f32, INK);
            self.field.draw_lookup_editor(cx);
            if let Some(error) = &self.editor_error {
                cx.line(
                    error,
                    t.text(crate::ui::theme::TypeRole::Body).size(t.px_f32(12.)),
                    Rect::new(field.x, field.bottom() + t.px(4.), field.w, t.px(16.)),
                    HAlign::Left,
                );
            }
            self.keyboard.draw(cx);
            return;
        }
        self.sheet.draw(cx);
        // Drawing the cached book page takes long enough that a warm lookup
        // may finish while the sheet chrome is drawn. Consume it before
        // laying out content so the first update can contain the definition.
        // The reply, or a request it repeated, may change which rows show.
        let request = self.request;
        if self.take_reply(t, true) || self.request != request {
            self.place(t);
        }
        let status = self.status();
        log::debug!("dictionary status draw: {status}, set {}", self.active_set);
        self.draw_header(cx);
        let rule = |cx: &mut DrawCx, y: i32, r: Rect| cx.fill(Rect::new(r.x, y, r.w, t.hairline), LINE);
        if let Some(p) = &mut self.picker {
            rule(cx, self.sheet.rect().y + t.px(44.), self.sheet.rect());
            p.draw(cx, &status);
            return;
        }
        if let Some((_, chooser)) = &mut self.chooser {
            rule(cx, self.sheet.rect().y + t.px(44.), self.sheet.rect());
            chooser.draw(cx);
            return;
        }
        if !self.keyboard.visible && self.on_dictionary() {
            self.draw_switcher(cx, &status);
        }
        if !self.keyboard.visible && self.on_wikipedia() {
            self.draw_wikipedia_row(cx);
        }
        if !self.keyboard.visible && self.tabs.current() == Tab::Translate {
            self.draw_translate_row(cx);
        }
        if self.edit_row() {
            self.field.draw(cx);
            self.search.draw(cx);
        }
        rule(
            cx,
            self.divider,
            Rect {
                x: self.sheet.rect().x,
                w: if self.landscape() { self.sheet.rect().w - t.px(56.) } else { self.sheet.rect().w },
                ..self.body_full
            },
        );
        if self.manage_shown() {
            self.manage.draw(cx);
        }
        self.paginate(cx);
        if let Some(pages) = &mut self.pages {
            let started = std::time::Instant::now();
            // Keep accents, italic overhangs and descenders in the controls' gap.
            let clip = self.body.inset(-t.mm(0.5).max(2));
            if let Err(e) = cx.text.draw_styled_page(cx.canvas, pages, self.pager.page, self.body, clip, t.hairline) {
                log::error!("dictionary page draw: {e:#}");
            }
            log::debug!("dictionary page draw: {:?}", started.elapsed());
        }
        if let Some(WordPress { hit: Some(Some(hit)), .. }) = &self.word_press {
            for r in &hit.rects {
                let r = r.inset_xy(-t.mm(0.5), 0);
                cx.canvas.invert_rect(r);
                cx.hint(r, RefreshMode::Fast);
            }
        }
        if let Some(list) = self.list.as_ref().filter(|l| l.fits()) {
            if self.on_wikipedia() {
                list.draw_lookup_results(cx);
            } else {
                list.draw_lookup(cx);
            }
        }
        if self.retry_shown() {
            self.retry.draw(cx);
        }
        if self.another_language_shown() {
            self.another_language.draw(cx);
        }
        if self.download_shown() {
            self.download.draw(cx);
        }
        if let Some(error) = &self.layout_error {
            cx.text.draw(cx.canvas, error, t.body, self.body, HAlign::Left);
        }
        if self.paged {
            rule(cx, self.pager.rect().y, self.pager.rect());
            self.navigation.draw(&self.pager, self.pager.rect(), self.screen, cx);
        }
        self.draw_toolbar(cx);
    }
}
