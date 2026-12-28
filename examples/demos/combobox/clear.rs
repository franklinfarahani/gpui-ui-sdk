// Adapted from UI SDK's clear example (Apache-2.0).
use super::variant::{framework_options, framework_parts_with_actions};
use crate::shared::{log, styles};
use gpui::{App, RenderOnce, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    combobox::{
        Combobox, ComboboxClear, ComboboxClearState, ComboboxController, ComboboxSelection,
        create_combobox_controller,
    },
    lists::ListEntry,
};
use std::{cell::RefCell, rc::Rc};

#[derive(IntoElement)]
struct Clear(ComboboxController);

impl RenderOnce for Clear {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let clear = ComboboxClear::bind(
            Button::new()
                .aria_label("Clear framework")
                .flex()
                .items_center()
                .justify_center()
                .size(px(36.))
                .focus_visible(styles::search_focus)
                .child(styles::x_icon()),
            ComboboxClearState { disabled: false },
            Default::default(),
            self.0,
            cx,
        );
        div()
            .absolute()
            .right(px(36.))
            .bottom_0()
            .when_some(clear, |slot, button| {
                slot.block_mouse_except_scroll()
                    .debug_selector(|| "clear-framework".into())
                    .child(button)
            })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window
        .use_state(cx, |window, cx| {
            let controller = create_combobox_controller();
            let pending = Rc::new(RefCell::new(None));
            let options = framework_options();
            let items = options.items.clone();
            let mut options = options.on_value_change({
                let pending = pending.clone();
                move |selection, details| {
                    let label = if let ComboboxSelection::Single(Some(key)) = selection {
                        items
                            .iter()
                            .find_map(|entry| match entry {
                                ListEntry::Item(item) if item.value == *key => {
                                    Some(item.label.as_ref())
                                }
                                _ => None,
                            })
                            .unwrap_or("Cleared")
                    } else {
                        "Cleared"
                    };
                    log(format!("{label} ({})", details.reason.as_str()));
                    pending.replace(Some(selection.clone()));
                }
            });
            options.controller = Some(controller.clone());
            options.value = Some(ComboboxSelection::Single(Some("sveltekit".into())));

            let mut parts = framework_parts_with_actions(2);
            let input = parts.input.clone();
            parts.input = Rc::new(move |editor| {
                div()
                    .relative()
                    .debug_selector(|| "clear-field".into())
                    .child(input(editor))
                    .child(Clear(controller.clone()))
            });
            let content = parts.content.clone();
            parts.content = Rc::new(move || content().debug_selector(|| "clear-results".into()));
            let combo = cx.new(|cx| {
                let mut combo = Combobox::new(options, cx);
                combo.set_parts(parts, cx);
                combo
            });
            window
                .observe(&combo, cx, move |combo, window, cx| {
                    combo.update(cx, |combo, cx| {
                        if let Some(value) = pending.take() {
                            combo.sync(Some(value), None, None, window, cx);
                        }
                    });
                })
                .detach();
            combo
        })
        .read(cx)
        .clone()
}
