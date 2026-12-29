// Adapted from UI SDK's Swipe Dismiss example (Apache-2.0).
use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt, App, Context, Pixels, Render, Role, Subscription, Task, Window,
    canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    drag_and_drop::{BindDragOptions, DRAG_THRESHOLD, DragBinding, DragEnd},
    number::{NumberRange, NumberSnap, ScrubEase, scrub_to},
};

use crate::shared::styles;

const TOASTS: [(&str, &str); 3] = [
    ("Event created", "Design review, Friday at 10:00"),
    ("Invite sent", "Inès Moreau can now edit"),
    ("Upload finished", "launch-video.mp4 is ready"),
];
const EXIT: Duration = Duration::from_millis(200);

struct Toast {
    text: (&'static str, &'static str),
    width: Rc<Cell<Pixels>>,
    binding: DragBinding,
    focus: gpui::FocusHandle,
    offset: Option<Pixels>,
    exit: Option<(Pixels, Pixels, Task<()>)>,
    hidden: bool,
    _activation: Subscription,
}

impl Toast {
    fn snaps_back(&self, offset: Pixels) -> bool {
        let width = f64::from(self.width.get());
        let range = NumberRange {
            min: -width,
            max: width,
            step: 1.,
            large_step: None,
            small_step: None,
            snap: Some(NumberSnap {
                points: &[0.],
                threshold: width * 0.3,
            }),
        };
        scrub_to(f64::from(offset), range, true, ScrubEase::Off)
            .point
            .is_some()
    }

    fn dismiss(&mut self, from: Pixels, direction: f32, cx: &mut Context<Self>) {
        if self.exit.is_some() || self.hidden {
            return;
        }
        let target = self.width.get() * direction;
        self.offset = None;
        if cx.reduce_motion() {
            self.hidden = true;
        } else {
            let task = cx.spawn(async move |owner, cx| {
                cx.background_executor().timer(EXIT).await;
                _ = owner.update(cx, |toast, cx| {
                    toast.hidden = true;
                    toast.exit = None;
                    cx.notify();
                });
            });
            self.exit = Some((from, target, task));
        }
        cx.notify();
    }
}

impl Render for Toast {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let width = self.width.clone();
        let (title, body) = self.text;
        let drag = self.offset;
        let past_snap = drag.is_some_and(|offset| !self.snaps_back(offset));
        let close = styles::button(Button::new(), false)
            .aria_label(format!("Dismiss {title}"))
            .child("×")
            .on_click(cx.listener(|view, _, _, cx| view.dismiss(px(0.), 1., cx)));
        let owner = cx.weak_entity();
        let handle = self.binding.handle(
            div()
                .relative()
                .flex_1()
                .flex()
                .flex_col()
                .child(title)
                .child(div().text_xs().text_color(colors.muted).child(body))
                .child(self.binding.touch_handle(move |_, window, cx| {
                    owner
                        .update(cx, |toast, cx| {
                            if toast.exit.is_some() {
                                return false;
                            }
                            toast.focus.focus(window, cx);
                            true
                        })
                        .unwrap_or(false)
                })),
        );
        let content = div()
            .id("toast")
            .debug_selector(move || title.into())
            .track_focus(&self.focus)
            .relative()
            .left(drag.unwrap_or(px(0.)))
            .w_full()
            .flex()
            .justify_between()
            .items_center()
            .gap_2()
            .p_2()
            .bg(colors.paper)
            .child(handle)
            .child(close);
        self.binding.keyboard(
            div()
                .id("dismiss-item")
                .role(Role::ListItem)
                .relative()
                .overflow_hidden()
                .rounded_md()
                .border_1()
                .border_color(colors.line)
                .child(
                    canvas(
                        move |bounds, _, _| width.set(bounds.size.width),
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .when_some(drag, |row, offset| {
                    let hint = div()
                        .absolute()
                        .size_full()
                        .flex()
                        .items_center()
                        .px_2()
                        .text_xs()
                        .text_color(if past_snap { colors.paper } else { colors.ink })
                        .bg(if past_snap {
                            colors.danger
                        } else {
                            colors.surface_2
                        })
                        .child(if past_snap {
                            "Release to dismiss"
                        } else {
                            "Dismiss"
                        });
                    row.child(if offset < px(0.) {
                        hint.justify_end()
                    } else {
                        hint
                    })
                })
                .child(if let Some((from, target, _)) = &self.exit {
                    let (from, target) = (*from, *target);
                    content
                        .with_animation("dismiss", Animation::new(EXIT), move |content, t| {
                            content.left(from + (target - from) * t)
                        })
                        .into_any_element()
                } else {
                    content.into_any_element()
                })
                .child(self.binding.listener()),
        )
    }
}

struct Notices(Vec<gpui::Entity<Toast>>);

impl Render for Notices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all_visible = self.0.iter().all(|toast| !toast.read(cx).hidden);
        div()
            .flex()
            .flex_col()
            .max_w(px(370.))
            .w_full()
            .gap_2()
            .child(
                styles::button(Button::new(), false)
                    .child("Show All")
                    .disabled(all_visible)
                    .on_click(cx.listener(|view, _, _, cx| {
                        for toast in &view.0 {
                            toast.update(cx, |toast, cx| {
                                toast.hidden = false;
                                toast.exit = None;
                                toast.offset = None;
                                cx.notify();
                            });
                        }
                    })),
            )
            .child(
                div()
                    .id("notifications")
                    .role(Role::List)
                    .aria_label("Notifications")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(
                        self.0
                            .iter()
                            .filter(|toast| !toast.read(cx).hidden)
                            .cloned(),
                    ),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("swipe-dismiss", cx, |window, cx| {
        Notices(
            TOASTS
                .into_iter()
                .map(|text| {
                    let toast = cx.new(|cx| {
                        let (binding, activation) = DragBinding::for_view(
                            BindDragOptions {
                                threshold: DRAG_THRESHOLD,
                                cancel_on_escape: true,
                                ..Default::default()
                            },
                            window,
                            cx,
                            |toast: &mut Toast, _, window, cx| {
                                toast.focus.focus(window, cx);
                                toast.exit.is_none()
                            },
                            |toast, sample, _, cx| {
                                toast.offset = Some(sample.x - sample.origin.x);
                                cx.notify();
                            },
                            |toast, end, _, cx| {
                                if let Some(offset) = toast.offset.take() {
                                    if matches!(end, DragEnd::Released(..))
                                        && !toast.snaps_back(offset)
                                    {
                                        toast.dismiss(offset, f32::from(offset).signum(), cx);
                                    }
                                    cx.notify();
                                }
                            },
                        );
                        Toast {
                            text,
                            width: Default::default(),
                            binding,
                            focus: cx.focus_handle(),
                            offset: None,
                            exit: None,
                            hidden: false,
                            _activation: activation,
                        }
                    });
                    cx.observe(&toast, |_, _, cx| cx.notify()).detach();
                    toast
                })
                .collect(),
        )
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::{mount, press};
    use gpui::{MouseButton, TestAppContext, point, px};
    use std::time::Duration;

    #[gpui::test]
    fn toast_drag_snaps_back_or_dismisses_after_release(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let view = mount("behaviors/swipe-dismiss", cx);
        let bounds = view.debug_bounds("Event created").unwrap();
        let at = bounds.center();
        let end = at + point(px(160.), px(0.));
        view.simulate_mouse_down(at, MouseButton::Left, Default::default());
        view.simulate_mouse_move(end, MouseButton::Left, Default::default());
        view.update(|window, cx| window.simulate_next_frame(cx));
        view.run_until_parked();
        assert!(view.debug_bounds("Event created").unwrap().origin.x > bounds.origin.x);
        press("escape", view);
        view.simulate_mouse_up(end, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert_eq!(view.debug_bounds("Event created"), Some(bounds));

        view.simulate_mouse_down(at, MouseButton::Left, Default::default());
        view.simulate_mouse_move(end, MouseButton::Left, Default::default());
        view.update(|window, cx| window.simulate_next_frame(cx));
        view.run_until_parked();
        view.simulate_mouse_up(end, MouseButton::Left, Default::default());
        view.run_until_parked();
        clock.advance_clock(Duration::from_millis(210));
        view.run_until_parked();
        assert!(view.debug_bounds("Event created").is_none());
    }
}
