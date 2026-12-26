// Adapted from UI SDK's bold shortcut example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    input::Textarea,
    platform::{ShortcutPlatform, aria_keyshortcuts, format_shortcut, is_apple, matches_shortcut},
    toggle::{Toggle, ToggleOptions, TogglePressedState},
};
use std::rc::Rc;

const SHORTCUT: &str = "mod+b";

#[derive(Default)]
struct BoldNote {
    bold: bool,
}

impl Render for BoldNote {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let platform = if is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        let colors = styles::colors();
        let view = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .capture_key_down(
                cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    if matches_shortcut(&event.keystroke, SHORTCUT, platform) {
                        this.bold = !this.bold;
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .child(
                Toggle::with_options(ToggleOptions {
                    pressed: Some(if self.bold {
                        TogglePressedState::True
                    } else {
                        TogglePressedState::False
                    }),
                    on_pressed_change: Some(Rc::new(move |pressed, _, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.bold = pressed;
                            cx.notify();
                        });
                    })),
                    ..Default::default()
                })
                .aria_label("Bold")
                .render(move |props, _, _, _| {
                    props
                        .apply(
                            div()
                                .border_1()
                                .border_color(colors.line)
                                .rounded_md()
                                .px_2()
                                .child(format!("Bold {}", format_shortcut(SHORTCUT, platform))),
                        )
                        .aria_keyshortcuts(aria_keyshortcuts(SHORTCUT, platform))
                }),
            )
            .child(
                Textarea::new()
                    .aria_label("Note")
                    .default_value("Press the shortcut while typing.")
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .p_2()
                    .h_16()
                    .text_size(gpui::px(13.))
                    .font_weight(if self.bold {
                        gpui::FontWeight::BOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    }),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| BoldNote::default())
}
