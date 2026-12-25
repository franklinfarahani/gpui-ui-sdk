use crate::shared::styles;
use gpui::{Div, FontWeight, div, hsla, prelude::*, px};

demos!(
    animation,
    basic,
    controlled,
    custom_rendering,
    dirty_form,
    form,
    from_menu,
    inline,
    modal,
    nested,
    payload,
    presentation,
    rtl,
    scrollable,
    shortcut,
    viewport,
);

pub(crate) fn button(text: impl IntoElement, solid: bool) -> Div {
    let colors = styles::colors();
    div()
        .flex()
        .items_center()
        .justify_center()
        .min_h(px(34.))
        .px_3()
        .rounded_md()
        .border_1()
        .border_color(colors.ink)
        .bg(if solid { colors.ink } else { colors.paper })
        .text_color(if solid { colors.paper } else { colors.ink })
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(text)
}

pub(crate) fn panel() -> Div {
    let colors = styles::colors();
    div()
        .relative()
        .flex()
        .flex_col()
        .gap_4()
        .max_w_full()
        .w(px(320.))
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(colors.line)
        .bg(colors.paper)
        .text_color(colors.ink)
}

pub(crate) fn centered() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
}

pub(crate) fn backdrop() -> Div {
    div().absolute().inset_0().bg(hsla(0., 0., 0., 0.45))
}

pub(crate) fn title(label: impl IntoElement) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_lg()
        .child(label)
}

pub(crate) fn description(label: impl IntoElement) -> Div {
    div()
        .text_sm()
        .text_color(styles::colors().muted)
        .child(label)
}

pub(crate) fn actions() -> Div {
    div().flex().justify_end().gap_2().flex_wrap()
}

use gpui::{AnyElement, App, FocusHandle, SharedString, Window};
use gpui_ui_sdk::{
    dialog::*,
    field::{Field, FieldLabel},
};
use std::rc::Rc;

struct Parts<P = ()> {
    root: Rc<Dialog<P>>,
    trigger: FocusHandle,
    panel: FocusHandle,
    cancel: FocusHandle,
    done: FocusHandle,
}

impl<P: Clone + PartialEq + 'static> Parts<P> {
    fn new(options: DialogOptions<P>, window: &mut Window, cx: &mut App) -> Self {
        Self {
            root: Rc::new(Dialog::new(options, window, cx)),
            trigger: cx.focus_handle().tab_stop(true),
            panel: cx.focus_handle(),
            cancel: cx.focus_handle().tab_stop(true),
            done: cx.focus_handle().tab_stop(true),
        }
    }

    fn trigger(
        &self,
        label: &'static str,
        shortcut: Option<&'static str>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        DialogTrigger::bind(
            &self.root,
            label.into(),
            self.trigger.clone(),
            DialogTriggerProps {
                shortcut: shortcut.map(Into::into),
                disabled: false,
                focusable_when_disabled: false,
                payload: None,
                label: Some(label.into()),
            },
            window,
            cx,
            |_| {
                button(label, false)
                    .debug_selector(|| "dialog-trigger".into())
                    .children(shortcut.map(|shortcut| {
                        DialogShortcut::bind(
                            DialogShortcutProps {
                                shortcut: Some(shortcut.into()),
                            },
                            |state| div().text_xs().ml_2().child(state.text),
                        )
                    }))
            },
        )
    }

    fn close(&self, label: &'static str, solid: bool, value: Option<&'static str>) -> AnyElement {
        let focus = if solid { &self.done } else { &self.cancel };
        DialogClose::bind(
            &self.root,
            label.into(),
            focus.clone(),
            DialogCloseProps {
                value: value.map(str::to_owned),
                label: Some(label.into()),
                ..Default::default()
            },
            |_| button(label, solid),
        )
    }

    fn shell(
        &self,
        title_text: impl Into<SharedString>,
        description_text: impl Into<SharedString>,
    ) -> Div {
        let title_text = title_text.into();
        let description_text = description_text.into();
        panel().child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(DialogTitle::bind(
                    &self.root,
                    title_text.clone(),
                    title(title_text),
                ))
                .child(DialogDescription::bind(
                    &self.root,
                    description_text.clone(),
                    description(description_text),
                )),
        )
    }

    fn surface(
        &self,
        props: DialogContentProps,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(DialogContentState<P>, &mut Window, &mut App) -> Div,
    ) -> Option<AnyElement> {
        DialogContent::bind(&self.root, self.panel.clone(), props, window, cx, render)
    }

    fn backdrop(&self) -> Option<AnyElement> {
        DialogBackdrop::bind(&self.root, |_| backdrop())
    }
}

fn input(label: &'static str, input: impl IntoElement + Styled) -> Field {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child(label))
        .child(
            input
                .w_full()
                .rounded_md()
                .border_1()
                .border_color(styles::colors().line)
                .p_2(),
        )
}

#[track_caller]
fn state(window: &mut Window, cx: &mut App, options: DialogOptions) -> Rc<Parts> {
    window
        .use_state(cx, |window, cx| Rc::new(Parts::new(options, window, cx)))
        .read(cx)
        .clone()
}
