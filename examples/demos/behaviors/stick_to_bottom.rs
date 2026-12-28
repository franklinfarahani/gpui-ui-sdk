// Adapted from UI SDK's Create Stick to Bottom example (Apache-2.0).
use crate::shared::{MONO_FONT, styles};
use gpui::{
    App, BoxShadow, Context, FocusHandle, KeyDownEvent, Render, Role, ScrollHandle, Task, Window,
    div, point, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    lists::{ScrollBehavior, StickToBottom, StickToBottomOptions, create_stick_to_bottom},
};
use std::time::Duration;

const STEPS: [&str; 5] = [
    "Resolving packages",
    "Compiling",
    "Bundling",
    "Checking types",
    "Running tests",
];
const ROW_HEIGHT: f32 = 20.;
const VIEW_HEIGHT: f32 = 192.;
const COUNT: usize = 80;

struct BuildLog {
    count: usize,
    tracker: StickToBottom,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _stream: Task<()>,
}

impl BuildLog {
    fn keyboard(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let mods = stroke.modifiers;
        if window.default_prevented() || mods.control || mods.alt || mods.platform {
            return;
        }
        let offset = -f32::from(self.scroll.offset().y);
        let page = f32::from(self.scroll.bounds().size.height);
        let target = match stroke.key.as_str() {
            "home" => Some(0.),
            "end" => {
                self.tracker.scroll_to_bottom(ScrollBehavior::Instant);
                None
            }
            "up" => Some(offset - ROW_HEIGHT),
            "down" => Some(offset + ROW_HEIGHT),
            "pageup" => Some(offset - page),
            "pagedown" => Some(offset + page),
            _ => return,
        };
        if let Some(target) = target {
            let end = f32::from(self.scroll.max_offset().y).max(0.);
            let target = target.clamp(0., end);
            self.scroll.set_offset(point(px(0.), px(-target)));
            self.tracker.scrolled(f64::from(target));
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for BuildLog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tracker.animate(window, cx);
        let colors = styles::colors();
        let state = self.tracker.get();
        let view = cx.weak_entity();
        let lines = (0..self.count).map(|index| {
            let text = if index == COUNT {
                "Done in 24s.".to_owned()
            } else {
                format!("{} ({}/80)", STEPS[index % STEPS.len()], index + 1)
            };
            div()
                .debug_selector(move || format!("stick-output-line-{index}"))
                .h(px(ROW_HEIGHT))
                .child(text)
        });
        let log = div()
            .on_children_prepainted(move |_, window, cx| {
                let view = view.clone();
                window.defer(cx, move |_, cx| {
                    _ = view.update(cx, |log, cx| {
                        let before = log.tracker.get();
                        let offset = -f64::from(log.scroll.offset().y);
                        let viewport = f64::from(log.scroll.bounds().size.height);
                        let extent = viewport + f64::from(log.scroll.max_offset().y);
                        let target = log.tracker.resize(extent, viewport, 0.);
                        if before != log.tracker.get() || (target - offset).abs() > 0.5 {
                            cx.notify();
                        }
                    });
                });
            })
            .id("build-output")
            .debug_selector(|| "stick-output".to_owned())
            .role(Role::Log)
            .aria_label("Build output")
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .h(px(VIEW_HEIGHT))
            .rounded_lg()
            .bg(colors.surface_1)
            .shadow(vec![
                BoxShadow::new(px(0.), px(0.), colors.line.into()).spread_radius(px(1.)),
            ])
            .focus_visible(styles::search_focus)
            .font_family(MONO_FONT)
            .text_size(px(12.))
            .line_height(px(ROW_HEIGHT))
            .child(div().p_3().children(lines))
            .on_key_down(cx.listener(Self::keyboard))
            .on_scroll(cx.listener(|_, _, window, cx| {
                let view = cx.weak_entity();
                window.defer(cx, move |_, cx| {
                    _ = view.update(cx, |log, cx| {
                        log.tracker.scrolled(-f64::from(log.scroll.offset().y));
                        cx.notify();
                    });
                });
            }));
        div().relative().w_full().max_w(px(320.)).child(log).when(
            !state.following && !state.at_bottom,
            |root| {
                root.child(
                    div()
                        .absolute()
                        .bottom_3()
                        .left_0()
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(
                            styles::button(Button::new(), state.unseen)
                                .aria_label("Jump to latest")
                                .h(px(28.))
                                .text_size(px(13.))
                                .focus_visible(styles::search_focus)
                                .child(
                                    div()
                                        .debug_selector(|| "stick-jump".to_owned())
                                        .child("Jump to latest"),
                                )
                                .on_click(cx.listener(|log, _, window, cx| {
                                    log.focus.focus(window, cx);
                                    log.tracker.scroll_to_bottom(ScrollBehavior::Smooth);
                                    cx.notify();
                                })),
                        ),
                )
            },
        )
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
