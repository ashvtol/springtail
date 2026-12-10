//! Toolbar search field. Plain text input only (no IME or text selection yet; see spec 002).

use crate::theme::theme;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, ParentElement,
    Render, Role, SharedString, Styled, Window, div, prelude::*, px,
};

pub enum SearchEvent {
    Changed(String),
}

pub struct SearchField {
    text: String,
    placeholder: SharedString,
    /// What VoiceOver calls the field.
    label: SharedString,
    focus: FocusHandle,
}

impl SearchField {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            text: String::new(),
            placeholder: "Search  (app: host: since:1h)".into(),
            label: "Search connections".into(),
            focus: cx.focus_handle(),
        }
    }

    /// The grey text shown while the field is empty.
    pub fn with_placeholder(mut self, text: &str) -> Self {
        self.placeholder = SharedString::from(text.to_owned());
        self
    }

    /// What VoiceOver calls the field.
    pub fn with_label(mut self, text: &str) -> Self {
        self.label = SharedString::from(text.to_owned());
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.to_owned();
        cx.emit(SearchEvent::Changed(self.text.clone()));
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _w: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.platform || k.modifiers.control {
            return;
        }
        match k.key.as_str() {
            "backspace" => {
                self.text.pop();
            }
            "escape" => self.text.clear(),
            "enter" | "tab" | "up" | "down" | "left" | "right" => return,
            _ => match &k.key_char {
                Some(ch) if !ch.chars().any(char::is_control) => self.text.push_str(ch),
                _ => return,
            },
        }
        cx.stop_propagation();
        cx.emit(SearchEvent::Changed(self.text.clone()));
        cx.notify();
    }
}

impl EventEmitter<SearchEvent> for SearchField {}

impl Focusable for SearchField {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SearchField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let p = &t.palette;
        let focused = self.focus.is_focused(window);
        let (shown, color): (SharedString, _) = if self.text.is_empty() {
            (self.placeholder.clone(), p.tertiary_label)
        } else {
            (self.text.clone().into(), p.label)
        };
        div()
            .id("search-field")
            .role(Role::SearchInput)
            .aria_label(self.label.clone())
            .debug_selector(|| "search-field".into())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_click(cx.listener(|this, _, window, cx| this.focus.focus(window, cx)))
            .w(px(220.))
            .h(px(26.))
            .px(px(t.spacing.s))
            .flex()
            .items_center()
            .gap(px(t.spacing.xs))
            .rounded(px(t.radius.control))
            .bg(p.content_background)
            .border_1()
            .border_color(if focused {
                p.accent.with_alpha(0.6)
            } else {
                p.separator
            })
            .text_size(px(t.typography.body))
            .child(div().text_color(p.secondary_label).child("⌕"))
            .child(
                // One line; when the text is wider than the field, show its end (where the
                // caret is) rather than wrapping.
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .when(!self.text.is_empty(), |d| d.justify_end())
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(color)
                            .child(shown),
                    ),
            )
            .when(focused, |d| {
                d.child(div().w(px(1.)).h(px(14.)).bg(p.accent))
            })
    }
}
