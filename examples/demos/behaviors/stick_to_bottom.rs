// Adapted from UI SDK's Create Stick to Bottom example (Apache-2.0).
use std::time::Duration;

use gpui::{
    App, Context, FocusHandle, Render, Role, ScrollHandle, Task, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    lists::{StickToBottom, StickToBottomOptions, create_stick_to_bottom},
};

const STEPS: [&str; 5] = [
    "Resolving packages",
    "Compiling",
    "Bundling",
    "Checking types",
    "Running tests",
];
const ROW_HEIGHT: f32 = 24.;
const VIEW_HEIGHT: f32 = 174.;
const COUNT: usize = 80;

struct BuildLog {
    count: usize,
    tracker: StickToBottom,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _stream: Task<()>,
}

impl Render for BuildLog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        let state = self.tracker.get();
        let view = cx.weak_entity();
        let lines = (0..self.count).map(|index| {
            let text = if index == COUNT {
                "Done in 24s.".to_owned()
            } else {
                format!("{} ({}/80)", STEPS[index % STEPS.len()], index + 1)
            };
            div().h(px(ROW_HEIGHT)).px_2().child(text)
        });
        let log = div()
            .on_children_prepainted(move |bounds, window, cx| {
                let extent = bounds
                    .iter()
                    .map(|bounds| f64::from(f32::from(bounds.size.height)))
                    .sum();
                let view = view.clone();
                window.defer(cx, move |_, cx| {
                    _ = view.update(cx, |log, cx| {
                        let before = log.tracker.get();
                        let offset = -f64::from(f32::from(log.scroll.offset().y));
                        let viewport = f64::from(f32::from(log.scroll.bounds().size.height));
                        log.tracker.scrolled(offset);
                        let target = log.tracker.resize(extent, viewport, 0.);
                        if before != log.tracker.get() || (target - offset).abs() > 0.5 {
                            cx.notify();
                        }
                    });
                });
            })
            .id("build-output")
            .role(Role::Log)
            .aria_label("Build output")
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .h(px(VIEW_HEIGHT))
            .border_1()
            .rounded_md()
            .border_color(colors.line)
            .text_sm()
            .children(lines);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .max_w(px(360.))
            .child(log)
            .when(!state.following && !state.at_bottom, |root| {
                root.child(
                    crate::shared::styles::button(Button::new(), false)
                        .child("Jump to latest")
                        .on_click(cx.listener(|log, _, _, cx| {
                            log.tracker.scroll_to_bottom();
                            cx.notify();
                        })),
                )
            })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-build-log", cx, |_, cx| {
        let scroll = ScrollHandle::new();
        let mut tracker = create_stick_to_bottom(StickToBottomOptions::default());
        tracker.connect(Some(scroll.clone()));
        let executor = cx.background_executor().clone();
        let stream = cx.spawn(async move |this, cx| {
            for count in 1..=COUNT + 1 {
                executor.timer(Duration::from_millis(250)).await;
                if this
                    .update(cx, |log: &mut BuildLog, cx| {
                        log.count = count;
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
        });
        BuildLog {
            count: 0,
            tracker,
            scroll,
            focus: cx.focus_handle().tab_stop(true),
            _stream: stream,
        }
    })
}
