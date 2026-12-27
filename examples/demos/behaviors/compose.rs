// Adapted from UI SDK's compose example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{App, Context, FocusHandle, IntoElement, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    kernel::{ChangeReason, with_source},
    popover::{
        Popover, PopoverContent, PopoverController, PopoverOptions, PopoverTrigger,
        PopoverTriggerProps,
    },
    popups::PopupChangeOptions,
};
use std::{cell::Cell, rc::Rc};

const EMOJIS: [&str; 6] = ["🎉", "👍", "❤️", "😂", "👀", "🚀"];

struct EmojiPicker {
    open: Rc<Cell<bool>>,
    popover: Popover,
    trigger: FocusHandle,
    panel: FocusHandle,
}

fn emoji_button(emoji: &'static str, popover: &PopoverController) -> Button {
    let api = popover.clone();
    Button::new()
        .id(emoji)
        .aria_label(emoji)
        .on_click(move |details, window, cx| {
            if api.is_open() {
                log(format!("Reacted with {emoji}"));
                with_source(details.source, || {
                    api.close(
                        PopupChangeOptions {
                            reason: Some(ChangeReason::ItemPress),
                            event: None,
                        },
                        None,
                        window,
                        cx,
                    );
                });
            }
        })
        .render(move |props, _, _, _| {
            let c = styles::colors();
            props
                .apply(
                    div()
                        .size(px(34.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .hover(move |style| style.bg(c.tint).border_color(c.ink))
                        .text_size(px(18.))
                        .line_height(px(18.))
                        .child(emoji),
                )
                .debug_selector(move || emoji.into())
                .focus_visible(styles::search_focus)
        })
}

impl Render for EmojiPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open.clone();
        // The picker owns open. The Popover proposes trigger and dismissal changes.
        self.popover.configure(
            PopoverOptions {
                open: Some(open.get()),
                on_open_change: Some(Rc::new(move |next, _| open.set(next))),
                ..Default::default()
            },
            window,
            cx,
        );

        let trigger = PopoverTrigger::bind(
            Some(&self.popover),
            "compose-react".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps {
                label: Some("React".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                let c = styles::colors();
                div()
                    .debug_selector(|| "compose-react".into())
                    .h(px(34.))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(c.ink)
                    .bg(c.surface_1)
                    .hover(move |style| style.bg(c.tint))
                    .focus_visible(styles::search_focus)
                    .child("React")
            },
        );

        let popover = self.popover.api().clone();
        let panel = PopoverContent::bind(
            &self.popover,
            self.panel.clone(),
            Default::default(),
            window,
            cx,
            move |_| {
                let c = styles::colors();
                // Build the item press handlers from the shared controller;
                // the picker and the placement behavior stay separate.
                styles::row()
                    .debug_selector(|| "compose-reactions".into())
                    .gap(px(4.))
                    .p(px(5.))
                    .rounded_lg()
                    .border_1()
                    .border_color(c.line)
                    .bg(c.surface_1)
                    .shadow_lg()
                    .children(EMOJIS.map(|emoji| emoji_button(emoji, &popover)))
            },
        );

        div().child(trigger).children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| EmojiPicker {
        open: Rc::new(Cell::new(false)),
        popover: Popover::new(Default::default(), window, cx),
        trigger: cx.focus_handle().tab_stop(true),
        panel: cx.focus_handle(),
    })
}

#[cfg(test)]
mod tests {
    use super::EMOJIS;
    use crate::{
        shared::LOGGED,
        tests::{click, focused, mount, nodes, press},
    };
    use gpui::TestAppContext;
    use gpui_ui_sdk::testing::settle;

    #[gpui::test]
    fn compose_renders_all_six_reactions_in_order_and_logs_one_pointer_pick(
        cx: &mut TestAppContext,
    ) {
        let view = mount("behaviors/compose", cx);
        assert!(view.debug_bounds("compose-reactions").is_none());

        click("compose-react", view);
        settle(view);
        let buttons = nodes("Button", view);
        let mut right = None;
        for emoji in EMOJIS {
            assert!(buttons.iter().any(|button| button["label"] == emoji));
            let bounds = view.debug_bounds(emoji).expect("emoji button is visible");
            assert!(right.is_none_or(|x| x <= bounds.left()));
            right = Some(bounds.right());
        }

        click("🚀", view);
        settle(view);
        assert_eq!(LOGGED.take(), ["Reacted with 🚀"]);
        assert!(view.debug_bounds("compose-reactions").is_none());
    }

    #[gpui::test]
    fn compose_keyboard_picks_a_reaction_and_escape_does_not_pick(cx: &mut TestAppContext) {
        let view = mount("behaviors/compose", cx);
        press("tab enter", view);
        settle(view);
        assert_eq!(focused(view)["label"], "🎉");
        press("tab enter", view);
        settle(view);
        assert_eq!(LOGGED.take(), ["Reacted with 👍"]);
        assert_eq!(focused(view)["label"], "React");
        assert!(view.debug_bounds("compose-reactions").is_none());

        press("enter", view);
        settle(view);
        assert!(view.debug_bounds("compose-reactions").is_some());
        press("escape", view);
        settle(view);
        assert!(view.debug_bounds("compose-reactions").is_none());
        assert_eq!(focused(view)["label"], "React");
        assert!(LOGGED.take().is_empty());
    }
}
