//! Test-only samples of the card: its layouts for `screens/fit_tests.rs`
//! and the Russian word-forms pack the card offers.

use super::*;

/// The card at both edges and while typing, with the pager where it has one.
pub(in crate::screens) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    use crate::{platform::Waker, store::Store, ui::fit::Parts};
    let root = std::env::temp_dir().join(format!("verso-lookup-fit-{}", std::process::id()));
    let worker = Rc::new(Worker::new(Store::at(root), Waker::new(|| {})));
    let word = |y| Rect::new(screen.w / 4, y, t.mm(15.0), t.mm(4.0));
    let line = t.dictionary_body.line_height().ceil() as i32;
    let mut samples = Vec::new();
    for word in [word(screen.h / 8), word(screen.h * 7 / 8)] {
        for typing in [false, true] {
            let mut l = Lookup::new("word", worker.clone(), t, screen, Some(word), Default::default());
            worker.cancel();
            // A definition of several pages.
            l.pending = false;
            l.state = State::Definition { entries: Vec::new(), base_forms: None };
            l.keyboard.visible = typing;
            l.paged = true;
            l.place(t);
            let mut buttons = vec![];
            if typing {
                buttons.push(l.search.rect());
            } else {
                buttons.extend([l.pager.rect()]);
                buttons.extend(l.actions.iter().map(Button::rect));
                buttons.extend([l.previous.rect(), l.switcher.rect(), l.next.rect()]);
            }
            let body = if typing { l.body_full } else { l.body };
            let mut parts = Parts::new("Lookup", l.sheet.rect(), buttons).body(l.heading, l.heading.h);
            parts = parts.body(body, 3 * line).dense(t.mm(7.0));
            if typing {
                parts = parts.keyboard(l.keyboard.rect());
            }
            samples.push(parts);
            if !typing {
                // A Russian miss: the field, and Download beside Manage.
                let mut l = Lookup::new("читала", worker.clone(), t, screen, Some(word), Default::default())
                    .with_forms_offer(Some(forms_pack()), t);
                worker.cancel();
                l.pending = false;
                l.state = State::NoResult;
                l.place(t);
                let rows = [l.search.rect(), l.previous.rect(), l.switcher.rect(), l.next.rect()];
                let buttons = rows.into_iter().chain([l.download.rect(), l.manage.rect()]);
                let buttons = buttons.chain(l.actions.iter().map(Button::rect));
                samples.push(Parts::new("Lookup Russian miss", l.sheet.rect(), buttons).dense(t.mm(7.0)));
            }
        }
    }
    samples
}

/// The Russian word-forms pack as `Updates::offer` returns it.
pub(crate) fn forms_pack() -> Module {
    Module {
        id: "wordforms-ru".into(),
        name: "Russian word forms".into(),
        description: String::new(),
        download: 2_800_000,
        unpacked: 9_000_000,
        min_app: None,
        hash: String::new(),
        install: "verso/wordforms".into(),
    }
}
