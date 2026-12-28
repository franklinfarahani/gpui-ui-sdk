use super::variant::{fruit_parts, fruits};
use crate::shared::styles;
use gpui::{App, RenderOnce, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxPresentation,
};
use std::{cell::Cell, rc::Rc};

#[derive(IntoElement)]
struct FieldValue(WeakEntity<Autocomplete>);

impl RenderOnce for FieldValue {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let value = self
            .0
            .upgrade()
            .map(|field| field.read(cx).get_value(cx))
            .unwrap_or_default();
        if value.is_empty() {
            div().text_color(styles::colors().muted).child("e.g. Mango")
        } else {
            div().child(value)
        }
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let height = window
        .use_state(cx, |_, _| Rc::new(Cell::new(px(0.))))
        .read(cx)
        .clone();
    height.set((window.viewport_size().height * 0.85 - px(60.)).max(px(40.)));
    window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                label: Some("Favorite fruit".into()),
                placeholder: Some("e.g. Mango".into()),
                items: fruits(),
                presentation: Some(ComboboxPresentation::Sheet),
                ..Default::default()
            },
            cx,
        );
        // The editor is mounted in the sheet header. Its trigger mirrors the current text.
        let owner = cx.weak_entity();
        let mut parts = fruit_parts("");
        parts.trigger = Some(Rc::new(move |state, button| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child("Favorite fruit")
                .child(
                    button
                        .w_full()
                        .bg(styles::colors().paper)
                        .when(state.open, |button| button.opacity(0.))
                        .rounded_md()
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .px_3()
                        .py_2()
                        .focus_visible(styles::search_focus)
                        .child(FieldValue(owner.clone())),
                )
        }));
        let input = parts.input;
        parts.input = Rc::new(move |editor| input(editor).bg(styles::colors().paper).p_2());
        parts.content = Rc::new(move || {
            div()
                .w_full()
                .max_h(height.get())
                .p_1()
                .bg(styles::colors().paper)
        });
        field.set_parts(parts, cx);
        field
    })
}
