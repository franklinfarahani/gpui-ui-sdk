// Adapted from UI SDK's Popup Controller example (Apache-2.0).
use crate::shared::{log, styles};
use futures_channel::oneshot;
use gpui::{
    App, Bounds, Context, FocusHandle, Pixels, Render, Role, Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    kernel::ChangeSource,
    label::Label,
    platform::Align,
    popover::{
        Popover, PopoverContent, PopoverContentProps, PopoverOptions, create_popover_controller,
    },
    popups::PopupOpenOptions,
};
use std::{cell::Cell, rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq)]
struct Spot {
    x: i32,
    y: i32,
}

struct Note {
    note: Popover<Spot, &'static str>,
    content: FocusHandle,
    timed: bool,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Render for Note {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let owner = cx.weak_entity();
        let control = Label::new()
            .map(styles::check_label)
            .child(
                Checkbox::new()
                    .map(styles::checkbox)
                    .checked(self.timed)
                    .on_checked_change(move |next, _, _, cx| {
                        let _ = owner.update(cx, |note, cx| {
                            note.timed = *next == true.into();
                            cx.notify();
                        });
                    })
                    .child(
                        CheckboxIndicator::new()
                            .map(styles::checkbox_indicator)
                            .child(styles::check_icon()),
                    ),
            )
            .child("Close by itself");
        let timed = self.timed;
        let open = self.note.api().clone();
        let bounds = self.bounds.clone();
        let measure = bounds.clone();
        let card = Button::new()
            .aria_label("Card")
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded_lg()
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_1)
            .text_color(colors.muted)
            .text_sm()
            .cursor(gpui::CursorStyle::Crosshair)
            .child("Click to leave a note")
            .on_click(move |event, window, cx| {
                let area = bounds.get();
                // Keyboard activation has no client coordinates in GPUI.
                let anchor = match event.source {
                    ChangeSource::Mouse | ChangeSource::Touch | ChangeSource::Pen => {
                        window.mouse_position()
                    }
                    _ => area.center(),
                };
                let local = anchor - area.origin;
                let signal = timed.then(|| {
                    let (abort, signal) = oneshot::channel();
                    let timer = cx.background_executor().timer(Duration::from_secs(2));
                    window
                        .spawn(cx, async move |_| {
                            timer.await;
                            let _ = abort.send(());
                        })
                        .detach();
                    signal
                });
                let answer = open.open(
                    PopupOpenOptions {
                        anchor: Some(anchor.into()),
                        payload: Some(Spot {
                            x: f32::from(local.x).round() as i32,
                            y: f32::from(local.y).round() as i32,
                        }),
                        signal,
                        ..Default::default()
                    },
                    window,
                    cx,
                );
                window
                    .spawn(cx, async move |_| {
                        let result = answer.await;
                        let value = result
                            .return_value
                            .map_or_else(String::new, |value| format!(", {value}"));
                        log(format!(
                            "Closed by {} ({}){value}",
                            gpui_ui_sdk::kernel::ChangeReason::from(result.reason).as_str(),
                            format!("{:?}", result.source).to_lowercase()
                        ));
                    })
                    .detach();
            });
        let close = self.note.api().clone();
        let content = PopoverContent::bind(
            &self.note,
            self.content.clone(),
            PopoverContentProps {
                align: Some(Align::Start),
                side_offset: Some(px(4.)),
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                let close = close.clone();
                div()
                    .debug_selector(|| "note-panel".into())
                    .w(px(188.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .when_some(state.payload, |panel, spot| {
                        let text = format!("A note at {}, {}", spot.x, spot.y);
                        panel.child(
                            div()
                                .id("note-spot")
                                .role(Role::Label)
                                .aria_label(text.clone())
                                .child(text),
                        )
                    })
                    .child(
                        div().debug_selector(|| "note-keep".into()).child(
                            styles::button(Button::new().aria_label("Keep"), true)
                                .child("Keep")
                                .on_click(move |_, window, cx| {
                                    close.close(Default::default(), Some("kept"), window, cx);
                                }),
                        ),
                    )
            },
        );
        styles::stack()
            .items_center()
            .child(
                styles::row()
                    .debug_selector(|| "note-timed".into())
                    .child(control),
            )
            .child(
                div()
                    .relative()
                    .w(px(288.))
                    .max_w_full()
                    .h(px(144.))
                    .debug_selector(|| "note-card".into())
                    .child(card)
                    .child(
                        canvas(move |area, _, _| measure.set(area), |_, (), _, _| {})
                            .absolute()
                            .inset_0(),
                    ),
            )
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("popup-controller", cx, |window, cx| Note {
        note: Popover::new(
            PopoverOptions {
                controller: Some(create_popover_controller()),
                ..Default::default()
            },
            window,
            cx,
        ),
        content: cx.focus_handle(),
        timed: false,
        bounds: Rc::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        shared::LOGGED,
        tests::{click, mount, nodes, press},
    };
    use gpui::{TestAppContext, point};
    use gpui_ui_sdk::testing::settle;

    #[gpui::test]
    fn timed_notes_report_the_spot_and_a_previous_timeout_cannot_close_the_next_note(
        cx: &mut TestAppContext,
    ) {
        let cx = mount("behaviors/popup-controller", cx);
        assert!(nodes("Button", cx).iter().any(|n| n["label"] == "Card"));
        click("note-timed", cx);
        settle(cx);
        let card = cx.debug_bounds("note-card").unwrap();
        let spot = card.origin + point(px(72.), px(38.));
        cx.simulate_click(spot, Default::default());
        settle(cx);
        assert!(
            nodes("Label", cx)
                .iter()
                .any(|n| n["label"] == "A note at 72, 38")
        );
        let panel = cx.debug_bounds("note-panel").unwrap();
        assert_eq!(panel.left(), spot.x);
        assert_eq!(panel.top(), spot.y + px(4.));
        cx.executor().advance_clock(Duration::from_secs(1));
        click("note-keep", cx);
        settle(cx);
        assert!(cx.debug_bounds("note-panel").is_none());
        assert_eq!(LOGGED.take(), ["Closed by imperative (programmatic), kept"]);
        click("note-card", cx);
        settle(cx);
        assert_eq!(LOGGED.take(), Vec::<String>::new());
        cx.executor().advance_clock(Duration::from_millis(1100));
        settle(cx);
        assert!(cx.debug_bounds("note-panel").is_some());
        assert_eq!(LOGGED.take(), Vec::<String>::new());
        cx.executor().advance_clock(Duration::from_millis(900));
        settle(cx);
        assert!(cx.debug_bounds("note-panel").is_none());
        assert_eq!(LOGGED.take(), ["Closed by imperative (programmatic)"]);
        click("note-timed", cx);
        settle(cx);
        click("note-card", cx);
        settle(cx);
        cx.executor().advance_clock(Duration::from_secs(3));
        settle(cx);
        assert!(cx.debug_bounds("note-panel").is_some());
        press("escape", cx);
        assert_eq!(LOGGED.take(), ["Closed by escape-key (keyboard)"]);
    }
}
