// Adapted from UI SDK's bind-drag example (Apache-2.0).
use super::bind_drag_collapse as sidebar;
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Pixels, Render, Role, Subscription, Window,
    canvas, div, prelude::*, px, relative,
};
use gpui_ui_sdk::{
    drag_and_drop::{BindDragOptions, DRAG_THRESHOLD, DragBinding, DragEnd},
    number::NumberScrub,
};
use std::{cell::Cell, rc::Rc};

pub(super) fn grip(
    binding: &DragBinding,
    focus: &FocusHandle,
    active: bool,
    window: &Window,
    on_press: impl Fn() + Clone + 'static,
) -> gpui::Stateful<gpui::Div> {
    let c = styles::colors();
    let outset = if window.viewport_size().width <= px(640.) || window.last_input_was_touch() {
        12.
    } else {
        6.
    };
    let line = if active { c.ink } else { c.line };
    let mouse = focus.clone();
    let touch = focus.clone();
    let on_touch = on_press.clone();
    let handle = div()
        .id("drag-handle")
        .debug_selector(|| "drag-handle".to_owned())
        .role(Role::Splitter)
        .aria_orientation(gpui::accesskit::Orientation::Vertical)
        .track_focus(focus)
        .tab_stop(true)
        .group("divider")
        .relative()
        .flex_none()
        .w(px(1. + 2. * outset))
        .mx(px(-outset))
        .h_full()
        .flex()
        .justify_center()
        .items_center()
        .cursor_ew_resize()
        .focus_visible(styles::search_focus)
        .child(
            div()
                .w(px(1.))
                .h_full()
                .bg(line)
                .group_hover("divider", move |s| s.bg(c.ink)),
        )
        .child(
            div()
                .absolute()
                .w(px(8.))
                .h(px(20.))
                .rounded(px(4.))
                .bg(c.surface_1)
                .border_1()
                .border_color(line)
                .group_hover("divider", move |s| s.border_color(c.ink)),
        )
        .child(binding.touch_handle(move |_, window, cx| {
            on_touch();
            touch.focus(window, cx);
            true
        }))
        .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
            if !window.default_prevented() {
                on_press();
                mouse.focus(window, cx);
            }
        });
    binding.handle(handle)
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Percentage,
    Sidebar,
}

struct Split {
    kind: Kind,
    value: f64,
    opened: f64,
    draft: Option<NumberScrub>,
    root: Rc<Cell<Bounds<Pixels>>>,
    binding: DragBinding,
    _activation: Subscription,
    focus: FocusHandle,
}

impl Split {
    fn commit(&mut self, value: f64) {
        self.value = value;
        if value > 0. {
            self.opened = value;
        }
    }

    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let next = match self.kind {
            Kind::Percentage => match key {
                "left" => (self.value - 5.).max(20.),
                "right" => (self.value + 5.).min(80.),
                _ => return,
            },
            Kind::Sidebar => {
                let Some(next) = sidebar::step(key, self.value, self.opened) else {
                    return;
                };
                next
            }
        };
        self.commit(next);
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Split {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = styles::colors();
        let measure = self.root.clone();
        let value = self.draft.map_or(self.value, |d| d.value);
        let handle = grip(
            &self.binding,
            &self.focus,
            self.draft.is_some(),
            window,
            || {},
        )
        .aria_numeric_value(value.round())
        .on_key_down(cx.listener(Self::keydown));
        let root = div()
            .relative()
            .debug_selector(|| "drag-root".to_owned())
            .flex()
            .w_full()
            .overflow_hidden()
            .rounded_lg()
            .bg(c.surface_1)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(0.), c.line.into()).spread_radius(px(1.)),
            ])
            .child(
                canvas(move |bounds, _, _| measure.set(bounds), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );
        let root = match self.kind {
            Kind::Percentage => {
                let pane = || div().min_w_0().flex().items_center().justify_center();
                root.h(px(160.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(
                        pane()
                            .flex_none()
                            .w(relative(value as f32 / 100.))
                            .child("Files"),
                    )
                    .child(
                        handle
                            .aria_label("Resize panes")
                            .aria_min_numeric_value(20.)
                            .aria_max_numeric_value(80.),
                    )
                    .child(pane().flex_1().child("Editor"))
            }
            Kind::Sidebar => sidebar::layout(root, handle, value, self.draft.and_then(|d| d.point)),
        };
        self.binding.keyboard(root.child(self.binding.listener()))
    }
}

pub(super) fn open(kind: Kind, window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, move |window, cx| {
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |_: &mut Split, _, _, _| true,
            |this, sample, _, cx| {
                let root = this.root.get();
                if root.size.width <= px(0.) {
                    return;
                }
                let offset = f64::from(f32::from(sample.x - root.left()));
                this.draft = Some(match this.kind {
                    Kind::Percentage => NumberScrub {
                        value: (offset / f64::from(f32::from(root.size.width)) * 100.)
                            .clamp(20., 80.)
                            .round(),
                        point: None,
                    },
                    Kind::Sidebar => sidebar::width_at(offset),
                });
                cx.notify();
            },
            |this, end, _, cx| {
                if let Some(draft) = this.draft.take() {
                    if matches!(end, DragEnd::Released(..)) {
                        this.commit(draft.point.unwrap_or(draft.value));
                    }
                    cx.notify();
                }
            },
        );
        let value = match kind {
            Kind::Percentage => 50.,
            Kind::Sidebar => sidebar::MIN,
        };
        Split {
            kind,
            value,
            opened: value,
            draft: None,
            root: Default::default(),
            binding,
            _activation: activation,
            focus: cx.focus_handle().tab_stop(true),
        }
    })
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    open(Kind::Percentage, window, cx)
}
