//! A single-line text field. Plain text input only (no IME or selection yet, like the
//! search field). Emits `Submitted` on Return and when focus leaves after an edit.

use crate::theme::theme;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, ParentElement,
    Render, Role, SharedString, Styled, Subscription, Window, div, prelude::*, px,
};

pub enum TextFieldEvent {
    /// The user finished an edit: pressed Return, or moved focus away after typing.
    Submitted(String),
}

pub struct TextField {
    id: SharedString,
    label: SharedString,
    placeholder: SharedString,
    text: String,
    /// Typed into since the text was last set or submitted.
    dirty: bool,
    /// Drawn with an error border.
    invalid: bool,
    focus: FocusHandle,
    _blur: Option<Subscription>,
}

impl TextField {
    /// `label` is what VoiceOver reads (R-UI-15).
    pub fn new(
        id: &str,
        label: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let blur = cx.on_blur(&focus, window, |this, _, cx| this.submit(cx));
        Self {
            id: SharedString::from(id.to_owned()),
            label: SharedString::from(label.to_owned()),
            placeholder: SharedString::from(placeholder.to_owned()),
            text: String::new(),
            dirty: false,
            invalid: false,
            focus,
            _blur: Some(blur),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Replaces the text without emitting anything (e.g. a new rule was selected).
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.to_owned();
        self.dirty = false;
        cx.notify();
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            self.invalid = invalid;
            cx.notify();
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.dirty {
            self.dirty = false;
            cx.emit(TextFieldEvent::Submitted(self.text.clone()));
        }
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
            "enter" => {
                // Return always submits, even unchanged text, so an error can be re-shown.
                self.dirty = true;
                self.submit(cx);
                cx.stop_propagation();
                return;
            }
            "tab" | "escape" | "up" | "down" | "left" | "right" => return,
            _ => match &k.key_char {
                Some(ch) if !ch.chars().any(char::is_control) => self.text.push_str(ch),
                _ => return,
            },
        }
        self.dirty = true;
        cx.stop_propagation();
        cx.notify();
    }
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl Focusable for TextField {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let p = &t.palette;
        let focused = self.focus.is_focused(window);
        let (shown, color): (SharedString, _) = if self.text.is_empty() {
            (self.placeholder.clone(), p.tertiary_label)
        } else {
            (self.text.clone().into(), p.label)
        };
        let id = self.id.clone();
        let border = if self.invalid {
            p.deny
        } else if focused {
            p.accent.with_alpha(0.6)
        } else {
            p.separator
        };
        div()
            .id(self.id.clone())
            .role(Role::TextInput)
            .aria_label(self.label.clone())
            .debug_selector(move || id.to_string())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_click(cx.listener(|this, _, window, cx| this.focus.focus(window, cx)))
            .w_full()
            .h(px(24.))
            .px(px(t.spacing.s))
            .flex()
            .items_center()
            .rounded(px(t.radius.control))
            .bg(p.content_background)
            .border_1()
            .border_color(border)
            .text_size(px(t.typography.body))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .when(focused && !self.text.is_empty(), |d| d.justify_end())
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
