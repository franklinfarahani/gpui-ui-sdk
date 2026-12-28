use super::variant::{fruit_parts, fruits};
use crate::shared::{search_popup::SearchPopup, styles};
use gpui::{App, RenderOnce, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteClear, AutocompleteOptions, AutocompleteTrigger},
    button::Button,
};
use std::rc::Rc;

#[derive(IntoElement)]
struct Actions(WeakEntity<Autocomplete>);

impl RenderOnce for Actions {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let actions = div().absolute().bottom_0().right_0().flex();
        let Some(field) = self.0.upgrade() else {
            return actions;
        };
        let api = field.read(cx).api();
        let clear =
            AutocompleteClear::default().bind(action("Clear", styles::x_icon()), api.clone(), cx);
        let trigger =
            AutocompleteTrigger::bind(action("Show fruits", styles::chevron_down_icon()), api, cx);
        actions
            .when_some(clear, |actions, clear| {
                actions.child(
                    div()
                        .block_mouse_except_scroll()
                        .debug_selector(|| "autocomplete-fruit-clear".into())
                        .child(clear),
                )
            })
            .child(
                div()
                    .block_mouse_except_scroll()
                    .debug_selector(|| "autocomplete-fruit-trigger".into())
                    .child(trigger),
            )
    }
}

fn action(label: &'static str, icon: styles::Icon) -> Button {
    Button::new()
        .aria_label(label)
        .flex()
        .items_center()
        .justify_center()
        .w(px(28.))
        .h(px(38.))
        .focus_visible(styles::search_focus)
        .child(icon)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let options = AutocompleteOptions {
            items: fruits(),
            label: Some("Fruit".into()),
            default_value: Some("Mango".into()),
            ..Default::default()
        };
        let owner = cx.weak_entity();
        let mut field = Autocomplete::new(options, cx);
        let mut parts = fruit_parts("Fruit");
        let popup = SearchPopup::default();
        let measure = popup.clone();
        parts.input = Rc::new(move |editor| {
            let measure = measure.clone();
            div()
                .flex()
                .flex_col()
                .gap_2()
                .on_children_prepainted(move |children, window, _| {
                    if let Some(field) = children.last() {
                        measure.measure(field, window);
                    }
                })
                .child("Fruit")
                .child(
                    div()
                        .relative()
                        .child(
                            editor
                                .w_full()
                                .border_1()
                                .border_color(styles::colors().input_edge)
                                .rounded_md()
                                .pl_3()
                                .pr(px(60.))
                                .py_2()
                                .focus_visible(styles::search_focus),
                        )
                        .child(Actions(owner.clone())),
                )
        });
        parts.content = Rc::new(move || popup.content());
        field.set_parts(parts, cx);
        field
    })
}
