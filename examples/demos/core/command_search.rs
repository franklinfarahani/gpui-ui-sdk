// Adapted from UI SDK's command-search example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{input::Input, text::fuzzy_score};

const COMMANDS: [&str; 7] = [
    "Git push",
    "Git pull",
    "Go to file",
    "Open settings",
    "Settings",
    "Résumé template",
    "Toggle sidebar",
];

struct CommandSearch {
    query: SharedString,
}

impl Render for CommandSearch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let value = cx.weak_entity();
        let mut results: Vec<_> = COMMANDS
            .into_iter()
            .map(|label| (label, fuzzy_score(label, &self.query)))
            .filter(|(_, score)| *score > 0.)
            .collect();
        results.sort_by(|a, b| b.1.total_cmp(&a.1));

        styles::stack()
            .child(
                Input::new()
                    .aria_label("Search commands")
                    .placeholder("Search commands…")
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .p_1()
                    .on_value_change(move |next, _, _, cx| {
                        let _ = value.update(cx, |this, cx| {
                            this.query = next.clone();
                            cx.notify();
                        });
                    }),
            )
            .child(
                div()
                    .id("command-search-results")
                    .role(gpui::Role::List)
                    .aria_label("Matching commands")
                    .children(
                        results
                            .into_iter()
                            .enumerate()
                            .map(|(index, (label, score))| {
                                let hint = format!("{score:.2}");
                                div()
                                    .id(label)
                                    .role(gpui::Role::ListItem)
                                    .aria_label(label)
                                    .aria_description(hint.clone())
                                    .aria_position_in_set(index + 1)
                                    .flex()
                                    .justify_between()
                                    .child(label)
                                    .child(
                                        styles::hint()
                                            .child(hint.clone())
                                            .debug_selector(move || hint.clone()),
                                    )
                            }),
                    ),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| CommandSearch {
        query: SharedString::default(),
    })
}
