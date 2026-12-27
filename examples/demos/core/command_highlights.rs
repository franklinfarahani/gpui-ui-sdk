// Adapted from UI SDK's command-highlights example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    input::Input,
    select::{Select, SelectContent, SelectItem, SelectTrigger, SelectValue},
    text::{MatchMode, fuzzy_score, match_ranges, match_segments},
};

const COMMANDS: [&str; 7] = [
    "Git push",
    "Git pull",
    "Go to file",
    "Open settings",
    "Settings",
    "Résumé template",
    "Toggle sidebar",
];

struct CommandHighlights {
    query: SharedString,
    mode: MatchMode,
}

impl Render for CommandHighlights {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let value = cx.weak_entity();
        let mode = cx.weak_entity();
        let results = COMMANDS.into_iter().filter_map(|label| {
            let ranges = match_ranges(label, &self.query, self.mode);
            let matches = self.query.trim().is_empty()
                || match self.mode {
                    MatchMode::Fuzzy => fuzzy_score(label, &self.query) > 0.,
                    _ => !ranges.is_empty(),
                };
            matches.then_some((label, ranges))
        });

        styles::stack()
            .child(
                Select::new()
                    .default_value("fuzzy")
                    .on_value_change(move |next, _, _, cx| {
                        let _ = mode.update(cx, |this, cx| {
                            this.mode = match next.as_deref() {
                                Some("contains") => MatchMode::Contains,
                                Some("startsWith") => MatchMode::StartsWith,
                                _ => MatchMode::Fuzzy,
                            };
                            cx.notify();
                        });
                    })
                    .child(
                        SelectTrigger::new()
                            .aria_label("Match")
                            .map(styles::trigger)
                            .child(SelectValue::new()),
                    )
                    .child(
                        SelectContent::new().map(styles::content).children(
                            [
                                ("fuzzy", "Fuzzy"),
                                ("contains", "Contains"),
                                ("startsWith", "Starts with"),
                            ]
                            .map(|(key, label)| {
                                SelectItem::new(key).map(styles::item).child(label)
                            }),
                        ),
                    ),
            )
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
                    .children(results.map(|(label, ranges)| {
                        div()
                            .id(label)
                            .role(gpui::Role::ListItem)
                            .aria_label(label)
                            .flex()
                            .when(!ranges.is_empty(), |row| row.text_color(colors.muted))
                            .children(match_segments(label, &ranges).into_iter().map(|run| {
                                let text = run.text;
                                div()
                                    .when(run.r#match, |highlight| {
                                        highlight
                                            .debug_selector(move || text.into())
                                            .text_color(colors.ink)
                                            .underline()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .child(text)
                            }))
                    })),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| CommandHighlights {
        query: SharedString::default(),
        mode: MatchMode::Fuzzy,
    })
}
