//! A window with one Select, for trying the component by hand.

use gpui::{
    Context, Entity, Focusable, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, px, rgb,
};
use gpui_ui_sdk::{Select, SelectValuesChanged, navigation::Item, theme::Palette};

const LETTERS: [&str; 4] = ["Alpha", "Beta", "Gamma", "Delta"];

pub(crate) struct Letters {
    select: Entity<Select>,
    changes: usize,
}

impl Letters {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let select = cx.new(|cx| {
            let mut items = LETTERS.map(Item::new);
            items[1].disabled = true;
            Select::new("Letter", items.into(), Some(0), window, cx)
        });
        cx.observe(&select, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&select, |this, _, _: &SelectValuesChanged, cx| {
            this.changes += 1;
            cx.notify();
        })
        .detach();
        window.focus(&select.focus_handle(cx), cx);
        Self { select, changes: 0 }
    }
}

impl Render for Letters {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let select = self.select.read(cx);
        let selected = select.value().map_or("None", |item| item.label.as_str());
        let highlighted = select.highlighted().map_or("None", |i| LETTERS[i]);
        let changes = self.changes;
        let focus = if select.focus_handle(cx).is_focused(window) {
            "trigger"
        } else if select.is_open() {
            "list"
        } else {
            "elsewhere"
        };

        #[cfg(target_family = "wasm")]
        window.set_window_title(&format!(
            "Letter · selected {selected} · highlighted {highlighted} · {changes} changes"
        ));

        let row = |name: &'static str, value: String| {
            div()
                .flex()
                .gap_2()
                .child(div().w(px(112.)).text_color(rgb(palette.muted)).child(name))
                .child(div().child(value))
        };
        div()
            .id("letters")
            .when(cfg!(target_family = "wasm"), |d| d.font_family("Geist"))
            .size_full()
            .overflow_hidden()
            .bg(rgb(palette.background))
            .text_color(rgb(palette.text))
            .text_sm()
            .p_3()
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                let m = stroke.modifiers;
                if stroke.key == "tab" && !m.alt && !m.control && !m.platform {
                    if m.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Letter"),
                    )
                    // Room for the four-row popup, so it opens over empty space.
                    .child(div().h(px(192.)).child(self.select.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(row("Selected", selected.into()))
                            .child(row("Highlighted", highlighted.into()))
                            .child(row("Change events", changes.to_string()))
                            .child(row("Focus", focus.into())),
                    ),
            )
    }
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    use gpui::{App, Bounds, QuitMode, WindowBounds, WindowOptions, size};
    let smoke = std::env::args().any(|arg| arg == "--smoke-test");
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(360.), px(360.)), cx);
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |window, cx| {
                    cx.set_global(Palette::for_appearance(window.appearance()));
                    window
                        .observe_window_appearance(|window, cx| {
                            cx.set_global(Palette::for_appearance(window.appearance()));
                            cx.refresh_windows();
                        })
                        .detach();
                    window.set_window_title("UI SDK Select");
                    if smoke {
                        window.on_next_frame(|window, _| {
                            window.on_next_frame(|window, _| {
                                println!("Select example reached its second frame");
                                window.remove_window();
                            });
                        });
                    }
                    cx.new(|cx| Letters::new(window, cx))
                },
            );
            cx.spawn(async move |cx| {
                opening.await.expect("open the select window");
                cx.update(|cx| cx.activate(true));
            })
            .detach();
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    fn shown(view: &Entity<Letters>, cx: &mut gpui::VisualTestContext) -> (String, String, usize) {
        view.read_with(cx, |letters, cx| {
            let select = letters.select.read(cx);
            (
                select.value().map_or("None", |i| i.label.as_str()).into(),
                select.highlighted().map_or("None", |i| LETTERS[i]).into(),
                letters.changes,
            )
        })
    }

    fn trigger_focused(view: &Entity<Letters>, cx: &mut gpui::VisualTestContext) -> bool {
        cx.update(|window, cx| {
            let select = view.read(cx).select.clone();
            select.focus_handle(cx).is_focused(window)
        })
    }

    #[gpui::test]
    fn escape_keeps_alpha_and_enter_commits_gamma(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Letters::new);
        assert_eq!(shown(&view, cx), ("Alpha".into(), "None".into(), 0));
        // Beta is disabled, so the second Down lands on Gamma.
        cx.simulate_keystrokes("down down escape");
        assert_eq!(shown(&view, cx), ("Alpha".into(), "None".into(), 0));
        assert!(trigger_focused(&view, cx));
        cx.simulate_keystrokes("down down");
        assert_eq!(shown(&view, cx), ("Alpha".into(), "Gamma".into(), 0));
        assert!(!trigger_focused(&view, cx));
        cx.simulate_keystrokes("enter");
        assert_eq!(shown(&view, cx), ("Gamma".into(), "None".into(), 1));
        assert!(trigger_focused(&view, cx));
    }

    #[gpui::test]
    fn tab_closes_the_list_without_committing(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Letters::new);
        cx.simulate_keystrokes("down down tab");
        assert_eq!(shown(&view, cx), ("Alpha".into(), "None".into(), 0));
    }
}
