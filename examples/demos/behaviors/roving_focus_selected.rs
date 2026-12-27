// Adapted from UI SDK's roving-focus-selected example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, IntoElement, Render, Role, Subscription, Toggled, Window, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{Orientation, RovingFocus, create_roving_focus},
    kernel::{Parts, commit},
};
use std::{cell::Cell, rc::Rc};

const SIZES: [&str; 4] = ["S", "M", "L", "XL"];

struct SizePicker {
    selected: Rc<Cell<usize>>,
    group: RovingFocus<usize>,
    _bindings: Vec<Subscription>,
}

impl Render for SizePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let chosen = self.selected.get();
        let mut group = styles::row()
            .id("size-picker")
            .role(Role::RadioGroup)
            .aria_label("Size");
        for item in self.group.items() {
            let index = *item.props;
            let size = SIZES[index];
            let selected = index == chosen;
            group = group.child(
                spatial_examples::button(
                    &self.group,
                    &item,
                    cx,
                    |this, key| {
                        if let Some(index) = SIZES.iter().position(|&size| size == key) {
                            this.selected.set(index);
                        }
                    },
                    move |this, window, cx| {
                        this.selected.set(index);
                        this.group.focus(Some(size.into()), window, cx);
                        cx.notify();
                    },
                )
                .role(Role::RadioButton)
                .aria_label(size)
                .aria_toggled(Toggled::from(selected))
                .size(px(38.))
                .flex_none()
                .flex()
                .justify_center()
                .items_center()
                .rounded_md()
                .border_1()
                .border_color(colors.line)
                .cursor_pointer()
                .when_else(
                    selected,
                    |item| item.bg(colors.ink).text_color(colors.paper),
                    |item| item.bg(colors.surface_1).text_color(colors.ink),
                )
                .focus_visible(move |style| style.border_2().border_color(colors.muted))
                .child(size),
            );
        }
        let output = format!("Size: {}", SIZES[chosen]);
        styles::stack().child(group).child(
            styles::hint()
                .id("size-output")
                .role(Role::Status)
                .aria_label(output.clone())
                .child(output),
        )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let selected = Rc::new(Cell::new(1));
        let preferred = selected.clone();
        let mut options = spatial_examples::options::<usize>("item");
        options.orientation = Some(Rc::new(|| Orientation::Horizontal));
        options.r#loop = Some(Rc::new(|| true));
        options.remember = false;
        options.preferred = Some(Rc::new(move |item| *item.props == preferred.get()));
        options.claims = options.preferred.clone();
        let group = create_roving_focus(options);
        let parts = Parts::default();
        let bindings = SIZES
            .into_iter()
            .enumerate()
            .map(|(index, size)| {
                let part = parts.ensure("item", &size.into(), cx);
                commit(&part, Rc::new(index));
                group.bind(part, window, cx)
            })
            .collect();
        group.check();
        SizePicker {
            selected,
            group,
            _bindings: bindings,
        }
    })
}
