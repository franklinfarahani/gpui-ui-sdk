use crate::shared::styles;
use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*};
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

struct Search {
    query: SharedString,
    highlights: bool,
    mode: MatchMode,
}

impl Render for Search {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let value = cx.weak_entity();
        let mode = cx.weak_entity();
        let mut results = COMMANDS.to_vec();
        if !self.query.trim().is_empty() {
            if self.highlights {
                results.retain(|label| !match_ranges(label, &self.query, self.mode).is_empty());
            } else {
                results.retain(|label| fuzzy_score(label, &self.query) > 0.);
                results.sort_by(|a, b| {
                    fuzzy_score(b, &self.query).total_cmp(&fuzzy_score(a, &self.query))
                });
            }
        }
        styles::stack()
            .when(self.highlights, |view| {
                view.child(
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
            })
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
                    .children(results.into_iter().map(|label| {
                        let ranges = if self.highlights {
                            match_ranges(label, &self.query, self.mode)
                        } else {
                            Vec::new()
                        };
                        div()
                            .id(label)
                            .role(gpui::Role::ListItem)
                            .aria_label(label)
                            .flex()
                            .children(match_segments(label, &ranges).into_iter().map(|run| {
                                div()
                                    .when(run.r#match, |highlight| {
                                        highlight
                                            .bg(colors.surface_2)
                                            .font_weight(gpui::FontWeight::BOLD)
                                    })
                                    .child(run.text.to_owned())
                            }))
                    })),
            )
    }
}

pub(crate) fn open(highlights: bool, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| Search {
        query: SharedString::default(),
        highlights,
        mode: MatchMode::Fuzzy,
    })
}
