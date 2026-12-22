//! Required-save recovery on the existing Reader. The I2.3 view never owns writes;
//! retries re-enter the same close/flush barriers with the retained in-memory state.
use super::*;
use crate::ui::layout::ReferenceViewport;
use crate::ui::widgets::recovery::Recovery;
use crate::ui::widgets::{Button, ButtonKind};

#[derive(Clone, Copy)]
enum Destination {
    Home,
    Settings,
}

impl Destination {
    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Settings => "Settings",
        }
    }
}

pub(super) enum Intent {
    Reading,
    Render,
    Annotations,
    Close(Leave),
    Barrier,
    /// Save before covering with Settings while retaining Reader-owned drafts.
    Settings,
    Rebuild,
}

pub(super) struct SaveRecovery {
    pub(super) intent: Intent,
    confirming: Option<Destination>,
    pub(super) routes: Option<[Button; 2]>,
    pub(super) view: Option<Recovery>,
    pub(super) render: Option<crate::screens::dictionaries::confirm::Confirmation<()>>,
}

impl Reader {
    pub(super) fn clear_render_recovery(&mut self) {
        if self.recovery.as_ref().is_some_and(|r| matches!(r.intent, Intent::Render)) {
            self.recovery = None;
        }
    }
    pub(super) fn unsaved(&self) -> bool {
        self.annotations.save_error.is_some()
            || self.required_save_failed
            || self.save_error.is_some()
            || (self.settings_save_pending && self.settings_save_at.is_none())
    }

    pub(super) fn show_save_recovery(&mut self, intent: Intent) {
        let cancel = Gesture::Cancel(crate::geom::Point::new(-1, -1));
        match &mut self.overlay {
            Overlay::Text(sheet) => {
                let _ = sheet.on_gesture(&cancel, &mut self.settings.typography);
            }
            Overlay::Menu(menu) => {
                let _ = menu.on_gesture(&cancel, false);
            }
            _ => {}
        }
        self.stats.pause(Moment::now());
        self.recovery = Some(SaveRecovery { intent, view: None, render: None, confirming: None, routes: None });
        self.worker.waker().wake();
    }

    pub(super) fn recovery_draw(&mut self, cx: &mut DrawCx) {
        let Some(state) = &mut self.recovery else { return };
        if matches!(state.intent, Intent::Render) {
            if state.render.is_none() {
                let mut view = crate::screens::dictionaries::confirm::Confirmation::new(cx.theme,
                    self.screen, (), "Couldn’t update the book",
                    format!("{}\n\nBook: {}\nThe last valid page remains. Keep reading or retry the current layout with the same text settings.",
                        self.error.as_deref().unwrap_or("Rendering failed"), if self.metadata.title.is_empty() { self.book_path.as_ref().map_or_else(|| self.id.clone(), |p| p.display().to_string()) } else { self.metadata.title.clone() })).recovery();
                view.cancel.label = "Keep reading".into();
                view.delete.label = "Retry layout".into();
                state.render = Some(view);
            }
            state.render.as_mut().unwrap().draw_reference(cx);
            return;
        }
        let title = if state.confirming.is_some() {
            "Leave without saving?"
        } else if matches!(state.intent, Intent::Annotations) {
            "Couldn't save annotations"
        } else if matches!(state.intent, Intent::Reading) {
            if self.save_error.is_none() && !self.required_save_failed && self.settings_save_pending {
                "Couldn't save text settings"
            } else {
                // The FIFO reports an untyped failure: position, status, view or
                // another required book write may have failed.
                "Couldn't finish saving"
            }
        } else {
            "Couldn't save before closing"
        };
        // The first failed required operation is not necessarily a position write,
        // and an I/O error is not necessarily full storage. Do not invent a cause.
        let (body, stay) = if state.confirming.is_some() {
            ("Unsaved progress, notes and other changes will be lost. Previously saved data will be kept.", "Cancel")
        } else {
            let stay = if matches!(state.intent, Intent::Reading | Intent::Annotations) {
                "Keep reading"
            } else {
                "Stay in book"
            };
            ("Changes not saved. Retry saving or choose where to go without saving.", stay)
        };
        let theme = cx.theme.with_reference(ReferenceViewport::new(self.screen));
        if state.view.is_none() {
            state.view = Recovery::new(self.screen, cx.theme, cx.text, title, body, 1, stay);
            if let Some(view) = &mut state.view {
                if state.confirming.is_some() {
                    view.buttons[1].label = "Leave book".into();
                } else {
                    let context = view.areas[2];
                    state.routes = Some(std::array::from_fn(|i| {
                        let destination = [Destination::Home, Destination::Settings][i];
                        let mut button = Button::control(destination.label(), ButtonKind::Secondary);
                        let column = view.buttons[i].hit_rect();
                        let visual = crate::geom::Rect::new(column.x, context.y, column.w, context.h);
                        button.place_with_hit(visual, visual.center_box(column.w, theme.px(44.0)));
                        button
                    }));
                }
            }
        }
        let Some(view) = &mut state.view else {
            log::error!("recovery panel does not fit the configured UI font");
            return;
        };
        let mut hints = Vec::new();
        let mut draw = DrawCx::new(cx.canvas, cx.text, cx.icons, &theme, &mut hints);
        view.sheet.draw(&mut draw);
        let facts = state.confirming.map(|dest| ("Destination", dest.label()));
        if !Recovery::body(&mut draw, &view.sheet, view.areas, title, body, facts.as_slice()) {
            log::error!("recovery feedback does not fit the configured UI font");
        }
        for button in state.routes.iter().flatten().chain(&view.buttons) {
            button.draw(&mut draw);
        }
        view.sheet.draw_border(&mut draw);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }

    pub(super) fn recovery_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.recovery.as_ref().is_some_and(|r| matches!(r.intent, Intent::Render)) {
            let mode = self.store.settings().pagination_swipe;
            let choice =
                self.recovery.as_mut().and_then(|r| r.render.as_mut()).and_then(|v| v.reference_gesture(g, cx, mode));
            match choice {
                Some(true) => {
                    self.recovery = None;
                    self.relayout();
                }
                Some(false) => self.recovery = None,
                None => {}
            }
            cx.redraw();
            return Action::None;
        }
        let Some(state) = &mut self.recovery else { return Action::None };
        cx.redraw();
        if let Some(routes) = &mut state.routes
            && let Some(i) = routes.iter_mut().position(|button| button.on_gesture(g))
        {
            state.confirming = Some([Destination::Home, Destination::Settings][i]);
            state.view = None;
            state.routes = None;
            return Action::None;
        }
        let choice = state.view.as_mut().and_then(|v| v.gesture(g));
        if let Some(destination) = state.confirming {
            match choice {
                Some(0) => {
                    state.confirming = None;
                    state.view = None;
                }
                Some(1) => {
                    return self.leave_unsaved(match destination {
                        Destination::Home => Leave::Home,
                        Destination::Settings => Leave::Settings,
                    });
                }
                _ => {}
            }
            return Action::None;
        }
        match choice {
            Some(0) => {
                self.annotations.save_deferred = true;
                self.recovery = None;
                Action::None
            }
            Some(1) => {
                let state = self.recovery.take().expect("recovery choice");
                match state.intent {
                    Intent::Render => unreachable!("render retry has its own operation"),
                    Intent::Annotations => {
                        self.annotations.save();
                        Action::None
                    }
                    Intent::Close(leave) => self.leave_book(leave, cx),
                    Intent::Settings => {
                        if self.save_for_relayout().is_err() {
                            self.show_save_recovery(Intent::Settings);
                        }
                        Action::None
                    }
                    Intent::Rebuild => {
                        if self.save_for_relayout().is_err() {
                            self.show_save_recovery(Intent::Rebuild);
                        }
                        Action::None
                    }
                    intent => match self.save_all_and_dictionary() {
                        Ok(()) => Action::None,
                        Err(_) => {
                            self.show_save_recovery(intent);
                            Action::None
                        }
                    },
                }
            }
            _ => Action::None,
        }
    }
}
