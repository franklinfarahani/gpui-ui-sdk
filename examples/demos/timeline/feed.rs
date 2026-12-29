use super::shared::{event, vertical};
use crate::shared::{log, styles};
use gpui::{AnyElement, App, Window, div, prelude::*};
use gpui_ui_sdk::button::Button;
use std::time::Duration;

const PAGE_SIZE: usize = 3;
const LOAD_DELAY: Duration = Duration::from_millis(600);

const UPDATES: &[(&str, &str, &str)] = &[
    ("Ada", "Nov 10", "Shipped the new onboarding flow."),
    ("Grace", "Nov 10", "Fixed the flaky upload test."),
    ("Linus", "Nov 9", "Moved the docs to the new theme."),
    ("Margaret", "Nov 9", "Wrote the launch checklist."),
    ("Ada", "Nov 8", "Cut search latency in half."),
    ("Grace", "Nov 7", "Added keyboard shortcuts to the editor."),
    ("Linus", "Nov 6", "Cleaned up the old billing code."),
    ("Margaret", "Nov 5", "Ran the accessibility review."),
    ("Ada", "Nov 4", "Started the mobile layout."),
];

pub(super) fn example(window: &mut Window, cx: &mut App) -> AnyElement {
    let state = window.use_keyed_state("timeline-team-feed", cx, |_, _| (PAGE_SIZE, false));
    let (count, busy) = *state.read(cx);
    let label = if busy { "Loading…" } else { "Load More" };
    styles::stack()
        .gap_4()
        .child(
            styles::button(Button::new(), false)
                .self_center()
                .disabled(busy || count >= UPDATES.len())
                .aria_label(label)
                .child(
                    div()
                        .debug_selector(|| "timeline-feed-load".into())
                        .child(label),
                )
                .on_click(move |_, window, cx| {
                    let (count, busy) = *state.read(cx);
                    if busy || count >= UPDATES.len() {
                        return;
                    }
                    state.update(cx, |state, cx| {
                        state.1 = true;
                        cx.notify();
                    });
                    let delay = cx.background_executor().timer(LOAD_DELAY);
                    let state = state.clone();
                    window
                        .spawn(cx, async move |cx| {
                            delay.await;
                            _ = cx.update(|_, cx| {
                                state.update(cx, |state, cx| {
                                    state.0 = (state.0 + PAGE_SIZE).min(UPDATES.len());
                                    state.1 = false;
                                    log(format!("Loaded {PAGE_SIZE} more updates"));
                                    cx.notify();
                                });
                            });
                        })
                        .detach();
                }),
        )
        .child(
            vertical(window, true, "Team updates")
                .feed(true)
                .busy(busy)
                .when(busy, |timeline| timeline.opacity(0.6))
                .children(UPDATES.iter().take(count).enumerate().map(
                    |(index, &(author, time, description))| {
                        event(
                            format!("update-{}", index + 1),
                            author,
                            time,
                            Some(description),
                            None,
                            false,
                        )
                    },
                )),
        )
        .into_any_element()
}
