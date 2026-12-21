//! A window with one Select, for trying the component by hand.

use gpui::{Context, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, px, rgb};
use gpui_ui_sdk::{select::*, theme::Palette};

const LETTERS: [&str; 4] = ["Alpha", "Beta", "Gamma", "Delta"];

pub(crate) struct Letters {
    select: SelectController,
    initial_focus: bool,
    highlighted: Option<usize>,
    changes: usize,
}

impl Letters {
    pub(crate) fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            select: SelectController::new(),
            initial_focus: true,
            highlighted: None,
            changes: 0,
        }
    }
    fn highlighted(&self) -> &'static str {
        if self.select.is_open() {
            self.highlighted.map_or("None", |i| LETTERS[i])
        } else {
            "None"
        }
    }
}

impl Render for Letters {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        if std::mem::take(&mut self.initial_focus) {
            let control = self.select.clone();
            window.defer(cx, move |window, cx| control.focus(window, cx));
        }
        let select = &self.select;
        let value = select.get_value();
        let selected = value.as_deref().unwrap_or(LETTERS[0]);
        let highlighted = self.highlighted();
        let owner = cx.weak_entity();
        let trigger_owner = owner.clone();
        let highlight_owner = owner.clone();
        let field = Select::new()
            .controller(select)
            .default_value(LETTERS[0])
            .on_highlight(move |_, details, _, cx| {
                let _ = highlight_owner.update(cx, |view, cx| {
                    view.highlighted = details.index;
                    cx.notify()
                });
            })
            .on_open_change(move |_, _, _, cx| {
                let _ = trigger_owner.update(cx, |_, cx| cx.notify());
            })
            .on_value_change(move |_, _, _, cx| {
                let _ = owner.update(cx, |view, cx| {
                    view.changes += 1;
                    cx.notify()
                });
            })
            .child(
                SelectTrigger::new()
                    .aria_label("Letter")
                    .flex()
                    .justify_between()
                    .border_1()
                    .border_color(rgb(palette.track))
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .child(SelectValue::new())
                    .child("▾"),
            )
            .child(
                SelectContent::new()
                    .bg(rgb(palette.surface))
                    .rounded_md()
                    .p_1()
                    .children(LETTERS.map(|name| {
                        SelectItem::new(name)
                            .disabled(name == "Beta")
                            .label(name)
                            .px_3()
                            .py_1()
                            .with_state(move |row, state| {
                                row.when(state.disabled, |r| r.opacity(0.5))
                                    .when(state.highlighted, |r| r.bg(rgb(palette.highlight)))
                            })
                            .child(name)
                    })),
            );
        let changes = self.changes;
        let focus = if select.trigger_focused(window, cx) {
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
                    .child(div().h(px(192.)).child(field))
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
    use gpui::{Entity, TestAppContext};

    fn shown(view: &Entity<Letters>, cx: &mut gpui::VisualTestContext) -> (String, String, usize) {
        view.read_with(cx, |letters, _| {
            (
                letters
                    .select
                    .get_value()
                    .map_or_else(|| "None".to_owned(), |s| s.to_string()),
                letters.highlighted().into(),
                letters.changes,
            )
        })
    }

    fn trigger_focused(view: &Entity<Letters>, cx: &mut gpui::VisualTestContext) -> bool {
        cx.update(|window, cx| {
            let select = view.read(cx).select.clone();
            select.trigger_focused(window, cx)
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
