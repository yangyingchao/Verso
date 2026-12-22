//! Approved single-column dictionary views and measured, whole-row geometry.

use super::*;
use crate::ui::theme::{INK, RULE};

impl Dictionaries {
    pub(super) fn layout(&mut self, base: &Theme) {
        let t = shell::theme(base, self.screen);
        let title = if let Some(editor) = &self.editor {
            match editor.field {
                Field::New => "New set",
                Field::Rename(_) => "Rename set",
                Field::Languages(_) => "Set languages",
            }
            .to_owned()
        } else {
            match &self.view {
                View::Sets => "Dictionaries".into(),
                View::Installed => "Installed dictionaries".into(),
                View::Set(_) => self.current_set().map_or("Dictionary set", |s| &s.name).into(),
                View::Languages(_) => "Set languages".into(),
                View::Dictionary(_, _) => "Dictionary".into(),
                View::WordForms => "Word forms".into(),
            }
        };
        self.top = shell::Header::new(&title, false, self.screen, &t);
        let s = self.screen;
        let c = Rect::new(s.x + t.px(16.), s.y + t.px(44.), s.w - t.px(32.), s.h - t.px(44.));
        let buttons: &[&str] = match &self.view {
            View::Set(id) if id != DEFAULT => &["Rename", "Languages", "Delete set"],
            View::Set(_) => &["Rename"],
            View::Languages(_) => &["Edit language codes"],
            _ => &[],
        };
        self.toolbar = buttons
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let mut button = Button::control(*label, ButtonKind::Secondary);
                if buttons.len() == 3 && i == 1 {
                    button.place(Rect::new(c.x, c.y, c.w, t.px(44.)), &t);
                } else {
                    let count = if buttons.len() == 3 { 2 } else { buttons.len() };
                    let position = if i == 2 { 1 } else { i };
                    let w = c.w / count as i32;
                    button.place(Rect::new(c.x + position as i32 * w, c.bottom() - t.px(44.), w, t.px(44.)), &t);
                }
                button.enabled = !self.pending;
                button
            })
            .collect();
        let actions_h = if buttons.is_empty() { 0 } else { t.px(56.) };
        // Resource tools are action rows at the root. Word forms keeps contextual rescan.
        let tools_h = if matches!(self.view, View::WordForms | View::Installed) { t.px(44.) } else { 0 };
        let forms = matches!(self.view, View::WordForms);
        let kind = if forms { ButtonKind::Secondary } else { ButtonKind::Text };
        self.rescan = Button::control(if forms { "Rescan" } else { "Rescan dictionaries" }, kind);
        self.folders = Button::control("Folders", kind);
        for (button, hit) in [&mut self.rescan, &mut self.folders]
            .into_iter()
            .zip(Rect::new(c.x, c.bottom() - tools_h, c.w, tools_h).columns(2, if forms { t.px(8.) } else { 0 }))
        {
            if forms {
                button.place_with_hit(hit.center_box(hit.w, t.px(38.)), hit);
            } else {
                button.place(hit, &t);
            }
        }
        let notice = if self.pending {
            t.px(24.)
        } else if !self.warnings.is_empty() {
            t.px(40.)
        } else {
            0
        };
        self.note = Rect::new(c.x, c.y, c.w, notice);
        self.pager.place(Rect::new(c.x, c.bottom() - actions_h - tools_h - t.px(44.), c.w, t.px(44.)), &t);
        let set_header = if matches!(self.view,View::Set(ref id)if id!=DEFAULT) {
            t.px(72.)
        } else if matches!(self.view, View::Set(_)) {
            t.px(28.)
        } else {
            0
        };
        self.note.y += set_header;
        self.list_rect =
            Rect::new(c.x, c.y + notice + set_header, c.w, self.pager.rect().y - c.y - notice - set_header);
        self.list.rows = match &self.view {
            View::Sets => self
                .sets_rows()
                .into_iter()
                .map(|row| match row {
                    SetsRow::Heading(label) => Row::new(label).inert(),
                    SetsRow::Set(i) => {
                        let set = &self.sets[i];
                        Row::new(&set.name)
                            .sub(format!(
                                "{} enabled · {}",
                                set.dictionaries.iter().filter(|d| !d.disabled).count(),
                                languages(set)
                            ))
                            .chevron()
                    }
                    SetsRow::New => Row::new("New set").icon(Icon::Plus),
                    SetsRow::Installed => Row::new("Installed dictionaries").chevron(),
                    SetsRow::Folders => Row::new("Folders").chevron(),
                    SetsRow::Get => Row::new("Get dictionaries").chevron(),
                    SetsRow::Rescan => Row::new("Rescan dictionaries"),
                })
                .collect(),
            View::Installed => self
                .dictionaries
                .iter()
                .map(|item| match item {
                    Item::Found(d) => Row::new(&d.name)
                        .sub(format!("{}{}", self.resource_state(d), d.location(&self.sources)))
                        .chevron(),
                    Item::Missing { id, .. } => Row::new(id).sub("Missing · preferences retained").chevron(),
                })
                .collect(),
            View::Set(_) => {
                let enabled = self.dictionaries.iter().filter(|d| !d.disabled()).count();
                let mut rank = 0;
                self.dictionaries
                    .iter()
                    .map(|item| {
                        let mut row = match item {
                            Item::Found(d) => Row::new(&d.name),
                            Item::Missing { id, .. } => Row::new(id).sub("Missing"),
                        };
                        if let Item::Found(d) = item {
                            let status = self.resource_state(d);
                            if !status.is_empty() {
                                row = row.sub(status.trim_end_matches(" · "));
                            }
                        }
                        if item.disabled() {
                            row.rank(None)
                        } else {
                            rank += 1;
                            row.rank(Some(rank)).reorder(rank > 1, rank < enabled)
                        }
                    })
                    .collect()
            }
            View::Languages(_) => self
                .language_choices()
                .iter()
                .map(|(code, name)| {
                    let owner = self.sets.iter().find(|s| s.languages.contains(code));
                    Row::new(format!("{name} · {code}"))
                        .sub(owner.map_or("Unassigned".into(), |s| format!("Assigned to {}", s.name)))
                        .toggle(owner.is_some_and(|s| s.id == self.set_id()))
                })
                .collect(),
            View::Dictionary(_, _) => self
                .dictionary()
                .map(|item| match item {
                    Item::Missing { id, .. } => vec![
                        Row::new("Missing dictionary").sub(id),
                        Row::new("Forget dictionary").sub("Remove its preferences from every set"),
                    ],
                    Item::Found(d) => {
                        let mut rows = vec![Row::new("Details").sub(&d.name).chevron(), Row::new("Retry reading")];
                        rows[1].enabled = d.error.is_some();
                        rows
                    }
                })
                .unwrap_or_default(),
            View::WordForms => self
                .word_forms
                .iter()
                .map(|forms| {
                    let name = format!("{} word forms", language_name(&forms.language));
                    if let Some(module) = self.offered(forms) {
                        return Row::new(name)
                            .sub(format!("Not installed · A {} download", file_size(module.download)));
                    }
                    Row::new(name).sub(match &forms.source {
                        WordFormsSource::NotInstalled => "Not installed".into(),
                        WordFormsSource::BuiltIn => "Built-in".into(),
                        WordFormsSource::Pack(source) => source.clone(),
                        WordFormsSource::Hunspell { name, .. } => format!("Hunspell {name}"),
                        WordFormsSource::Unsupported { encoding, .. } => {
                            format!("Unsupported encoding {encoding} · use a UTF-8 copy")
                        }
                        WordFormsSource::Error(_) => "Couldn’t be read · Tap for details".into(),
                    })
                })
                .collect(),
        };
        if self.pending {
            for row in &mut self.list.rows {
                row.enabled = false;
            }
        }
        self.list.slot = t.px(44.);
        self.list.place(self.list_rect, t.px(44.), 0);
        self.pager.set(self.list.page, self.list.page_count());
        self.entries.clear();
    }
    fn resource_state(&self, d: &Dictionary) -> String {
        if self.unprepared.contains(&d.id) {
            "Needs preparation · ".into()
        } else if d.error.is_some() {
            "Read error · ".into()
        } else {
            String::new()
        }
    }
    pub(super) fn language_summary(&self) -> String {
        self.current_set().map_or_else(String::new, |set| {
            if set.languages.is_empty() {
                "Not assigned".into()
            } else {
                set.languages
                    .iter()
                    .map(|code| format!("{} · {code}", language_name(code)))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        })
    }
    /// The same semantic style owns wrapping, vertical allocation and pixels.
    fn label_style(&self, index: usize, t: &Theme) -> crate::gfx::TextStyle {
        if matches!(self.view, View::Sets) {
            match self.sets_rows().get(index) {
                Some(SetsRow::New) => t.body.weight(crate::gfx::Weight::SemiBold),
                Some(SetsRow::Rescan) => t.body,
                _ => t.body.weight(crate::gfx::Weight::Medium),
            }
        } else {
            t.body
        }
    }
    pub(super) fn measure(&mut self, t: &Theme, text: &mut TextRenderer) {
        let mut action_x = self.list_rect.x;
        for (i, button) in self.toolbar.iter_mut().enumerate() {
            if matches!(self.view, View::Set(ref id) if id != DEFAULT) && i == 1 {
                continue;
            }
            action_x += shell::place_action(button, action_x, self.screen.bottom() - t.px(56.), t, text) + t.px(8.);
        }
        let set = matches!(self.view, View::Set(_));
        if matches!(self.view,View::Set(ref id)if id!=DEFAULT) {
            let value = self.language_summary();
            let button = &mut self.toolbar[1];
            let r = button.rect();
            let width = r.w - t.px(120.);
            let height = (text.measure(&value, t.body, Some(width as f32)).1.ceil() as i32 + t.px(16.)).max(t.px(44.));
            button.place(Rect { h: height, ..r }, t);
            self.note.y = r.y + height + t.px(28.);
            self.list_rect.y = self.note.bottom();
        }
        let heading =
            |i| matches!(self.view, View::Sets) && matches!(self.sets_rows().get(i), Some(SetsRow::Heading(_)));
        let mut heights: Vec<_> = self
            .list
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                if heading(i) {
                    return t.px(if matches!(self.sets_rows().get(i), Some(SetsRow::Heading("Resources"))) {
                        44.
                    } else {
                        32.
                    });
                }
                let width = self.list_rect.w
                    - t.px(if set {
                        172.
                    } else if matches!(self.view, View::Languages(_)) {
                        54.
                    } else {
                        24.
                    });
                let h = text.measure(&row.label, self.label_style(i, t), Some(width as f32)).1.ceil() as i32;
                let sub = row.sub.as_ref().map_or(0, |s| text.measure(s, t.small, Some(width as f32)).1.ceil() as i32);
                (h + sub + t.px(if matches!(self.view, View::Sets) { 8. } else { 16. })).max(t.px(if set {
                    if self.screen.w > self.screen.h { 56. } else { 88. }
                } else {
                    44.
                }))
            })
            .collect();
        // Reserve the footer only when complete measured records require it.
        let footer = self.pager.rect();
        let area = Rect { h: footer.bottom() - self.list_rect.y, ..self.list_rect };
        use crate::screens::settings::pagination::{Band, pack};
        let mut bands = Vec::new();
        let mut starts = vec![0];
        let mut title = 0;
        for (i, &height) in heights.iter().enumerate() {
            if heading(i) {
                title = height;
                continue;
            }
            bands.push(Band { fixed: (height > t.control_target()).then_some(height), title, gap: 0 });
            starts.push(i + 1);
            title = 0;
        }
        let plan = pack(t, area.h, &bands);
        for (i, band) in bands.iter().enumerate() {
            if band.fixed.is_none() {
                heights[starts[i + 1] - 1] = plan.row;
            }
        }
        self.list_rect = if plan.ranges.len() == 1 { area } else { Rect { h: area.h - footer.h, ..area } };
        let ranges = plan.ranges.into_iter().map(|r| starts[r.start]..starts[r.end]).collect();
        self.fit_error = !self.list.place_ranges(self.list_rect, heights, ranges);
        if !self.pending
            && let Some(index) = self.restore_first.take().or_else(|| {
                self.follow_dictionary.take().and_then(|id| self.dictionaries.iter().position(|d| d.id() == id))
            })
        {
            self.list.page = self.list.page_of_index(index);
        }
        self.pager.set(self.list.page, self.list.page_count());
        let mut previous = std::mem::take(&mut self.entries);
        if set && !self.fit_error {
            let enabled = self.dictionaries.iter().filter(|d| !d.disabled()).count();
            for (index, r) in self.list.visible() {
                let old = previous.iter().position(|e| e.index == index && e.rect == r).map(|at| previous.remove(at));
                let Entry { mut details, mut toggle, mut up, mut down, .. } = old.unwrap_or_else(|| Entry {
                    index,
                    rect: r,
                    details: Button::control("", ButtonKind::Text),
                    toggle: Toggle::control(!self.dictionaries[index].disabled()),
                    up: IconButton::control(Icon::ChevronUp),
                    down: IconButton::control(Icon::ChevronDown),
                });
                details.enabled = !self.pending;
                details.place(Rect { w: r.w - t.px(132.), ..r }, t);
                let target = Rect::new(r.right() - t.px(132.), r.center().y - t.px(22.), t.px(44.), t.px(44.));
                toggle.on = !self.dictionaries[index].disabled();
                toggle.enabled = !self.pending;
                toggle.place_with_hit(target.right() - t.px(5.), target.center().y, t, target);
                up.size = Some(t.px(14.));
                up.enabled = !self.pending && index > 0 && !self.dictionaries[index].disabled();
                up.place(Rect::new(target.right(), target.y, t.px(44.), t.px(44.)));
                down.size = Some(t.px(14.));
                down.enabled = !self.pending && index + 1 < enabled;
                down.place(Rect::new(target.right() + t.px(44.), target.y, t.px(44.), t.px(44.)));
                self.entries.push(Entry { index, rect: r, details, toggle, up, down });
            }
        }
    }
    pub(super) fn draw_rows(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        if self.fit_error {
            cx.paragraph("This dictionary name is too tall to display here.", t.small, self.list_rect, HAlign::Left);
            return;
        }
        for (i, r) in self.list.visible() {
            let row = &self.list.rows[i];
            if matches!(self.view, View::Sets) && matches!(self.sets_rows().get(i), Some(SetsRow::Heading(_))) {
                shell::heading(&row.label, r, cx);
                continue;
            }
            let set = matches!(self.view, View::Set(_));
            let fg = INK;
            let x = r.x
                + t.px(if set {
                    20.
                } else if row.icon.is_some() {
                    24.
                } else {
                    0.
                });
            let width = r.w
                - t.px(if set {
                    172.
                } else if matches!(self.view, View::Languages(_)) {
                    54.
                } else {
                    24.
                });
            let h = cx.text.measure(&row.label, self.label_style(i, t), Some(width as f32)).1.ceil() as i32;
            let sub_h = row.sub.as_ref().map_or(0, |s| cx.text.measure(s, t.small, Some(width as f32)).1.ceil() as i32);
            let y = r.y + (r.h - h - sub_h) / 2;
            if let Some(icon) = row.icon {
                cx.icon(icon, Rect::new(r.x, r.center().y - t.px(8.), t.px(16.), t.px(16.)), t.px(16.), INK);
            }
            let style = self.label_style(i, t);
            cx.paragraph(&row.label, style.gray(fg), Rect::new(x, y, width, h), HAlign::Left);
            if let Some(sub) = &row.sub {
                cx.paragraph(sub, t.small.gray(INK2), Rect::new(x, y + h, width, sub_h), HAlign::Left);
            }
            if set {
                if !self.dictionaries[i].disabled() {
                    cx.line(&(i + 1).to_string(), t.small, Rect::new(r.x, r.y, t.px(16.), r.h), HAlign::Left);
                }
                cx.icon(
                    Icon::ChevronRight,
                    Rect::new(r.right() - t.px(148.), r.center().y - t.px(8.), t.px(12.), t.px(16.)),
                    t.px(12.),
                    fg,
                );
            } else if matches!(row.accessory, crate::ui::widgets::list::Accessory::Chevron) {
                cx.icon(Icon::ChevronRight, Rect::new(r.right() - t.px(16.), r.y, t.px(16.), r.h), t.px(12.), INK2);
            }
            if let crate::ui::widgets::list::Accessory::Toggle(on) = row.accessory {
                let mut toggle = Toggle::control(on);
                toggle.place(r.right(), r.center().y, t);
                toggle.draw(cx);
            }
            if !(matches!(self.view, View::Sets) && matches!(self.sets_rows().get(i), Some(SetsRow::New))) {
                cx.hline(r.bottom(), r.x, r.right(), t.hairline, RULE);
            }
        }
        for e in &self.entries {
            e.toggle.draw(cx);
            if !self.dictionaries[e.index].disabled() {
                e.up.draw(cx);
                e.down.draw(cx);
            }
        }
    }
    /// The pack a dictionary in the Downloads folder came from, as
    /// `installed.json` recorded it.
    pub(super) fn downloaded_pack(&self, d: &Dictionary) -> Option<verso_update::Pack> {
        if !self.sources.get(d.source).is_some_and(|s| s.downloads) {
            return None;
        }
        let id = d.path.parent()?.file_name()?.to_str()?;
        let folder = crate::dictionary::downloads::Folder::new(self.store.dictionary_downloads_dir());
        crate::dictionary::downloads::Installed::read(&folder).pack(id).cloned()
    }
    pub(super) fn sets_rows(&self) -> Vec<SetsRow> {
        let mut rows = vec![SetsRow::Heading("Dictionary sets")];
        rows.extend((0..self.sets.len()).map(SetsRow::Set));
        rows.extend([
            SetsRow::New,
            SetsRow::Heading("Resources"),
            SetsRow::Installed,
            SetsRow::Folders,
            SetsRow::Get,
            SetsRow::Rescan,
        ]);
        rows
    }
    /// The offered pack, for the word-forms row that is it.
    pub(super) fn offered(&self, forms: &WordFormsStatus) -> Option<&Module> {
        self.offer.as_ref().filter(|_| forms.language == "ru" && forms.source == WordFormsSource::NotInstalled)
    }
}

/// The details text for a word-form language: its source or error, its
/// Hunspell files and the Hunspell dictionaries it doesn't use.
pub(super) fn word_forms_details(forms: &WordFormsStatus) -> String {
    let name = language_name(&forms.language);
    let mut text = match &forms.source {
        WordFormsSource::NotInstalled => {
            return format!(
                "Not installed. When a release offers it, {name} word forms are in Settings → Updates & downloads → \
                 Downloads."
            );
        }
        WordFormsSource::BuiltIn => "Built into Verso.".into(),
        WordFormsSource::Pack(source) => format!("Source: {source}"),
        WordFormsSource::Hunspell { name: dictionary, encoding, .. } => {
            format!("Source: Hunspell dictionary {dictionary} ({encoding}).")
        }
        WordFormsSource::Unsupported { name: dictionary, encoding } => format!(
            "The Hunspell dictionary {dictionary} uses the {encoding} encoding, which Verso can’t read, so {name} words \
             get no base forms. Install a UTF-8 copy of it and tap Rescan."
        ),
        WordFormsSource::Error(error) => {
            format!("Couldn’t be read, so {name} words get no base forms. Rescan tries again.\n\n{error}")
        }
    };
    if !forms.files.is_empty() {
        text.push_str(&format!("\n\nFiles in the hunspell folder: {}", forms.files.join(", ")));
    }
    if !forms.unused.is_empty() {
        let why = match forms.source {
            WordFormsSource::BuiltIn | WordFormsSource::Pack(_) => format!("{name} uses its own word forms"),
            _ => "only the first by name is used".into(),
        };
        text.push_str(&format!("\n\nNot used ({why}): {}", forms.unused.join(", ")));
    }
    text.push_str(&format!(
        "\n\nWhen a dictionary has no entry for a selected {name} word, Verso looks up its base forms instead."
    ));
    text
}

/// Whether Russian word forms are worth offering: a set covers Russian and
/// the pack isn't installed.
pub(super) fn wants_russian_forms(sets: &[Set], forms: &[WordFormsStatus]) -> bool {
    sets.iter().any(|s| s.languages.iter().any(|l| l == "ru"))
        && forms.iter().any(|f| f.language == "ru" && f.source == WordFormsSource::NotInstalled)
}

fn languages(set: &Set) -> String {
    if set.id == DEFAULT {
        "Fallback set".into()
    } else if set.languages.is_empty() {
        "No languages assigned".into()
    } else {
        set.languages
            .iter()
            .map(|code| {
                let name = language_name(code);
                if name == code { code.clone() } else { format!("{name} ({code})") }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}
