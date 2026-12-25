use crate::shared::{
    dialog::{backdrop, button, description, title},
    styles,
};
use gpui::{AnyElement, App, Div, FocusHandle, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    drawer::*,
    field::{Field, FieldLabel},
};
use std::rc::Rc;

demos!(
    action_sheet,
    basic,
    nested,
    non_modal,
    outlet,
    rtl,
    scrollable,
    sides,
    snap_points
);

struct Parts {
    root: Rc<Drawer>,
    trigger: FocusHandle,
    content: FocusHandle,
    close: FocusHandle,
}

impl Parts {
    fn new(options: DrawerOptions, window: &mut Window, cx: &mut App) -> Self {
        Self {
            root: Rc::new(Drawer::new(options, window, cx)),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            close: cx.focus_handle().tab_stop(true),
        }
    }

    fn trigger(&self, label: &'static str, window: &mut Window, cx: &mut App) -> AnyElement {
        DrawerTrigger::bind(
            &self.root,
            label.into(),
            self.trigger.clone(),
            DrawerTriggerProps {
                label: Some(label.into()),
                ..Default::default()
            },
            window,
            cx,
            |_| button(label, false),
        )
    }

    fn close(&self, label: &'static str, solid: bool, value: Option<&'static str>) -> AnyElement {
        close(&self.root, self.close.clone(), label, solid, value)
    }

    fn backdrop(&self) -> Option<AnyElement> {
        DrawerBackdrop::bind(&self.root, |_| backdrop())
    }

    fn surface(
        &self,
        label: impl Into<SharedString>,
        hint: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(DrawerContentState, &mut Window, &mut App) -> Div,
    ) -> Option<AnyElement> {
        DrawerContent::bind(
            &self.root,
            self.content.clone(),
            DrawerContentProps {
                label: Some(label.into()),
                description: Some(hint.into()),
                ..Default::default()
            },
            window,
            cx,
            render,
        )
    }

    fn heading(&self, label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
        let label = label.into();
        let hint = hint.into();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(DrawerTitle::bind(&self.root, label.clone(), title(label)))
            .child(DrawerDescription::bind(
                &self.root,
                hint.clone(),
                description(hint),
            ))
    }
}

#[track_caller]
fn state(window: &mut Window, cx: &mut App, options: DrawerOptions) -> Rc<Parts> {
    window
        .use_state(cx, |window, cx| Rc::new(Parts::new(options, window, cx)))
        .read(cx)
        .clone()
}

fn close(
    root: &Drawer,
    focus: FocusHandle,
    label: &'static str,
    solid: bool,
    value: Option<&'static str>,
) -> AnyElement {
    DrawerClose::bind(
        root,
        label.into(),
        focus,
        DrawerCloseProps {
            label: Some(label.into()),
            value: value.map(str::to_owned),
            ..Default::default()
        },
        |_| button(label, solid),
    )
}

fn panel() -> Div {
    let colors = styles::colors();
    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(colors.line)
        .bg(colors.paper)
        .text_color(colors.ink)
}

fn grip() -> Div {
    div()
        .w(px(38.))
        .h(px(4.))
        .rounded_full()
        .bg(styles::colors().line)
}

fn resize(root: &Drawer) -> impl IntoElement {
    DrawerHandle::bind(root, "Resize", |_| {
        div()
            .flex()
            .items_center()
            .justify_center()
            .h(px(21.))
            .cursor_pointer()
            .child(grip())
    })
}

fn field(label: &'static str, input: impl IntoElement + Styled) -> Field {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child(label))
        .child(
            input
                .w_full()
                .p_2()
                .border_1()
                .border_color(styles::colors().line)
                .rounded_md(),
        )
}

fn detail(text: &'static str) -> Div {
    div()
        .text_sm()
        .text_color(styles::colors().muted)
        .child(text)
}
