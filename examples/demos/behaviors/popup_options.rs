// Adapted from UI SDK's popup-options example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{App, Context, Div, FocusHandle, IntoElement, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    kernel::ChangeReason,
    label::Label,
    popups::{
        Modal, POPOVER_PRESET, PopupContentProps, PopupController, PopupOptions, PopupTriggerProps,
        create_popup, popup_close, popup_content, popup_trigger,
    },
};
use std::{cell::Cell, rc::Rc, time::Duration};

struct Cart {
    popup: PopupController,
    trigger: FocusHandle,
    content: FocusHandle,
    open: Rc<Cell<bool>>,
    modal: bool,
    open_on_hover: bool,
    dismissible: bool,
    likes: usize,
}

fn button(label: &'static str, id: &'static str, solid: bool) -> Div {
    let colors = styles::colors();
    div()
        .debug_selector(move || id.to_owned())
        .h(px(if solid { 28. } else { 34. }))
        .px(px(if solid { 10. } else { 14. }))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(colors.ink)
        .when(solid, |button| {
            button.bg(colors.ink).text_color(colors.paper)
        })
        .when(!solid, |button| {
            button.bg(colors.surface_1).text_color(colors.ink)
        })
        .focus_visible(styles::search_focus)
        .child(label)
}

impl Cart {
    fn option(
        label: &'static str,
        selector: &'static str,
        checked: bool,
        write: impl Fn(&mut Self, bool) + 'static,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let owner = cx.weak_entity();
        Label::new()
            .map(styles::check_label)
            .child(
                Checkbox::new()
                    .aria_label(label)
                    .checked(checked)
                    .map(styles::checkbox)
                    .on_checked_change(move |checked, _, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            write(this, *checked == true.into());
                            cx.notify();
                        });
                    })
                    .child(
                        CheckboxIndicator::new()
                            .map(styles::checkbox_indicator)
                            .child(styles::check_icon()),
                    ),
            )
            .child(
                div()
                    .debug_selector(move || selector.to_owned())
                    .child(label),
            )
    }
}

impl Render for Cart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let desired_open = self.open.clone();
        self.popup.configure(
            PopupOptions {
                open: Some(self.open.get()),
                modal: Some(if self.modal { Modal::Full } else { Modal::None }),
                open_on_hover: self.open_on_hover,
                delay: Some(Duration::from_millis(200)),
                dismissible: Some(self.dismissible),
                on_open_change: Some(Rc::new(move |open, details| {
                    log(format!(
                        "{} by {}",
                        if open { "Opened" } else { "Closed" },
                        details.reason.as_str()
                    ));
                    desired_open.set(open);
                })),
                on_dismiss_attempt: Some(Rc::new(|details| {
                    log(format!(
                        "Kept open: {}",
                        ChangeReason::from(details.reason).as_str()
                    ));
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let trigger = popup_trigger(
            &self.popup,
            "cart".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some("Cart".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| button("Cart", "cart-trigger", false),
        );
        let popup = self.popup.clone();
        let colors = styles::colors();
        let content = popup_content(
            &self.popup,
            self.content.clone(),
            PopupContentProps {
                side_offset: Some(px(6.)),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .debug_selector(|| "cart-panel".to_owned())
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_3()
                    .p_3()
                    .rounded_lg()
                    .bg(colors.surface_1)
                    .border_1()
                    .border_color(colors.line)
                    .child("2 items, $48")
                    .child(popup_close(
                        &popup,
                        "checkout",
                        None,
                        button("Check Out", "cart-checkout", true)
                            .id("checkout")
                            .aria_label("Check Out"),
                    ))
            },
        );
        let owner = cx.weak_entity();
        let likes = format!("Likes {}", self.likes);
        styles::stack()
            .child(
                styles::row().child(trigger).child(
                    styles::button(Button::new().aria_label(likes.clone()), false)
                        .child(
                            div()
                                .debug_selector(|| "cart-likes".to_owned())
                                .child(likes),
                        )
                        .on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                this.likes += 1;
                                cx.notify();
                            });
                        }),
                ),
            )
            .child(
                styles::row()
                    .flex_wrap()
                    .child(Self::option(
                        "Modal",
                        "cart-modal",
                        self.modal,
                        |this, value| this.modal = value,
                        cx,
                    ))
                    .child(Self::option(
                        "Open on hover",
                        "cart-hover",
                        self.open_on_hover,
                        |this, value| this.open_on_hover = value,
                        cx,
                    ))
                    .child(Self::option(
                        "Dismissible",
                        "cart-dismissible",
                        self.dismissible,
                        |this, value| this.dismissible = value,
                        cx,
                    )),
            )
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Cart {
        popup: create_popup(POPOVER_PRESET, Some(false), None),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        open: Rc::default(),
        modal: false,
        open_on_hover: false,
        dismissible: true,
        likes: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        shared::LOGGED,
        tests::{click, mount, nodes, press},
    };
    use gpui::{Modifiers, TestAppContext};
    use gpui_ui_sdk::testing::settle;

    #[gpui::test]
    fn cart_options_refuse_dismissal_and_checkout_still_closes(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-options", cx);
        click("cart-likes", view);
        click("cart-dismissible", view);
        click("cart-modal", view);
        click("cart-trigger", view);
        settle(view);
        assert!(view.debug_bounds("cart-panel").is_some());
        assert_eq!(LOGGED.take(), ["Opened by trigger-press"]);

        press("escape", view);
        settle(view);
        assert!(view.debug_bounds("cart-panel").is_some());
        assert_eq!(LOGGED.take(), ["Kept open: escape-key"]);
        click("cart-likes", view);
        settle(view);
        assert!(view.debug_bounds("cart-panel").is_some());
        assert_eq!(LOGGED.take(), ["Kept open: outside-press"]);

        assert!(
            nodes("Button", view)
                .iter()
                .any(|node| node["label"] == "Check Out")
        );
        click("cart-checkout", view);
        settle(view);
        assert!(view.debug_bounds("cart-panel").is_none());
        assert_eq!(LOGGED.take(), ["Closed by close-press"]);
        assert!(
            nodes("Button", view)
                .iter()
                .any(|node| node["label"] == "Likes 1")
        );
    }

    #[gpui::test]
    fn cart_options_enable_a_delayed_hover_on_the_mounted_trigger(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-options", cx);
        let trigger = view.debug_bounds("cart-trigger").unwrap().center();
        let checkbox = view.debug_bounds("cart-hover").unwrap().center();
        view.simulate_mouse_move(trigger, None, Modifiers::none());
        view.executor().advance_clock(Duration::from_millis(210));
        settle(view);
        assert!(view.debug_bounds("cart-panel").is_none());

        view.simulate_mouse_move(checkbox, None, Modifiers::none());
        click("cart-hover", view);
        view.simulate_mouse_move(trigger, None, Modifiers::none());
        settle(view);
        assert!(view.debug_bounds("cart-panel").is_none());
        view.executor().advance_clock(Duration::from_millis(210));
        settle(view);
        assert!(view.debug_bounds("cart-panel").is_some());
        assert_eq!(LOGGED.take(), ["Opened by trigger-hover"]);
    }
}
