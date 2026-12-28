// Adapted from UI SDK's inline-edit-fields and inline-edit-profile examples (Apache-2.0).
use super::{
    inline_edit_fields::{PRODUCT, valid_price},
    inline_edit_profile::{PROFILE, card, pencil},
};
use crate::shared::styles;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, Render, Role, Subscription, Window,
    div, prelude::*,
};
use gpui_ui_sdk::{
    button::Button,
    input::editor::{Textarea, TextareaOptions},
    kernel::Store,
    lists::{
        EditorMode, InlineEdit, InlineEditKey, InlineEditOptions, InlineEditReason,
        create_inline_edit,
    },
    text::TextInput,
};
use std::{cell::RefCell, rc::Rc};

type Row = (&'static str, &'static str);

struct Rows {
    profile: bool,
    rows: &'static [Row],
    values: Rc<RefCell<Vec<String>>>,
    focus: Vec<FocusHandle>,
    edit: InlineEdit,
    input: Option<EditControl>,
    blur: Option<Subscription>,
    _change: Option<Subscription>,
}

enum EditControl {
    Single(Entity<TextInput>),
    Multi(Entity<Textarea>),
}

impl EditControl {
    fn focus(&self, cx: &App) -> FocusHandle {
        match self {
            Self::Single(input) => input.read(cx).focus_handle(cx),
            Self::Multi(input) => input.read(cx).focus_handle(cx),
        }
    }

    fn value<'a>(&self, cx: &'a App) -> (&'a str, bool) {
        match self {
            Self::Single(input) => {
                let input = input.read(cx);
                (input.value(), input.is_composing())
            }
            Self::Multi(input) => {
                let input = input.read(cx);
                (input.value(), input.is_composing())
            }
        }
    }

    fn element(&self) -> AnyElement {
        match self {
            Self::Single(input) => input.clone().into_any_element(),
            Self::Multi(input) => input.clone().into_any_element(),
        }
    }
}

impl Rows {
    fn bind(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self._change = None;
        let label = if self.profile {
            self.rows[index].0
        } else {
            "Value"
        };
        let Some(draft) = self.edit.draft() else {
            return;
        };
        let (input, focus) = if label == "About" {
            let input = cx.new(|cx| {
                Textarea::new(
                    TextareaOptions {
                        label: label.into(),
                        default_value: draft.to_owned(),
                        rows: 3,
                        auto_resize: false,
                        ..Default::default()
                    },
                    cx,
                )
            });
            let focus = input.read(cx).focus_handle(cx);
            (EditControl::Multi(input), focus)
        } else {
            let input = cx.new(|cx| TextInput::new(label, window, cx).with_default_value(draft));
            let focus = input.read(cx).focus_handle(cx);
            if label == "Name" {
                self._change = Some(
                    cx.subscribe(&input, |_, _, _: &gpui_ui_sdk::text::TextChanged, cx| {
                        cx.notify()
                    }),
                );
            }
            (EditControl::Single(input), focus)
        };
        let selection = self.edit.bind_input(
            focus.clone(),
            window.focused(cx),
            self.focus.get(index).cloned(),
            window,
            cx,
        );
        if selection.is_some_and(|range| !range.is_empty()) {
            match &input {
                EditControl::Single(input) => {
                    input.update(cx, |input, cx| input.select_all(window, cx));
                }
                EditControl::Multi(input) => {
                    input.update(cx, |input, cx| input.select_all(window, cx));
                }
            }
        }
        self.input = Some(input);
        let bound = focus.clone();
        self.blur = Some(cx.on_blur(&focus, window, move |view, _, cx| {
            if view.edit.editing().is_none()
                || view
                    .input
                    .as_ref()
                    .is_none_or(|input| input.focus(cx) != bound)
            {
                return;
            }
            view.blur(cx);
        }));
        cx.notify();
    }

    fn blur(&mut self, cx: &mut Context<Self>) {
        if let Some(input) = &self.input {
            self.edit.set_text(input.value(cx).0);
            if self.edit.end(InlineEditReason::FocusOut, None) {
                self.input = None;
                self._change = None;
                self.blur = None;
            }
            cx.notify();
        }
    }

    fn keydown(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.input.as_ref() else {
            return;
        };
        let (value, composing) = input.value(cx);
        self.edit.set_text(value);
        let mode = EditorMode {
            multiline: matches!(input, EditControl::Multi(_)),
            composing,
        };
        let active = self.edit.editing();
        match self.edit.input_keydown(event, mode, window, cx) {
            InlineEditKey::Ignored => return,
            InlineEditKey::Rejected => return,
            result => {
                self.input = None;
                self.blur = None;
                self._change = None;
                if !self.profile
                    && result == InlineEditKey::Saved(InlineEditReason::TabKey)
                    && let Some(index) = self
                        .rows
                        .iter()
                        .position(|row| Some(row.0) == active.as_deref())
                    && let Some(next) =
                        index.checked_add_signed(if event.keystroke.modifiers.shift {
                            -1
                        } else {
                            1
                        })
                    && let Some(handle) = self.focus.get(next)
                {
                    handle.focus(window, cx);
                }
            }
        }
        cx.notify();
    }

    fn control(&self, index: usize, button: Button, cx: &Context<Self>) -> Button {
        let label = self.rows[index].0;
        button.on_click(cx.listener(move |this, _, window, cx| {
            if this.edit.start(label, None, InlineEditReason::Imperative) {
                this.bind(index, window, cx);
            }
        }))
    }

    fn editor(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let input = self.input.as_ref().expect("active editor");
        let invalid = self.profile
            && self.edit.editing().as_deref() == Some("Name")
            && input.value(cx).0.is_empty();
        div()
            .id("editor")
            .flex_1()
            .min_w_0()
            .rounded_md()
            .bg(colors.surface_1)
            .border_1()
            .border_color(if invalid { colors.danger } else { colors.ink })
            .px_2()
            .py_1()
            .child(input.element())
            .capture_key_down(cx.listener(Self::keydown))
    }

    fn member_field(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let label = self.rows[index].0;
        let colors = styles::colors();
        let mut field = div().id(label).flex().w_full().items_start().gap_2();
        if self.edit.editing().as_deref() == Some(label) {
            field = field.child(self.editor(cx));
        } else {
            let value = self.values.borrow()[index].clone();
            let empty = value.is_empty();
            let placeholder = match label {
                "Role" => "Add a role",
                "Location" => "Add a location",
                "About" => "Add a few words about yourself",
                _ => "",
            };
            let text = if empty { placeholder.to_owned() } else { value };
            field = field.child(
                div()
                    .id("value")
                    .role(Role::Label)
                    .aria_label(text.clone())
                    .flex_1()
                    .min_w_0()
                    .when(empty || label == "Role", |el| el.text_color(colors.muted))
                    .when(label == "Name", |el| {
                        el.font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .py_1()
                    .when(empty, |el| el.italic())
                    .child(text),
            );
        }
        field
            .child(self.control(
                index,
                pencil().aria_label(format!("Edit {}", label.to_lowercase())),
                cx,
            ))
            .into_any_element()
    }

    fn product(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let rename = self.control(
            0,
            styles::button(Button::new().aria_label("Rename"), false).child("Rename"),
            cx,
        );
        let active = self.edit.editing();
        let fields = self.rows.iter().enumerate().map(|(index, &(label, _))| {
            let mut text = self.values.borrow()[index].clone();
            if label == "Price" {
                text.insert(0, '$');
            }
            let focus = self.focus[index].clone();
            let row = div()
                .id(label)
                .role(Role::ListItem)
                .aria_label(label)
                .aria_description(text.clone())
                .track_focus(&focus)
                .tab_stop(true)
                .flex()
                .items_center()
                .h(gpui::px(36.))
                .px_3()
                .gap_3()
                .rounded_md()
                .hover(move |el| el.bg(colors.tint))
                .focus(move |el| el.border_1().border_color(colors.ink))
                .when(label == "SKU", |row| {
                    row.text_color(colors.muted)
                        .a11y_synthetic_children(|tree| tree.parent_node().set_read_only())
                })
                .child(styles::hint().w(gpui::px(40.)).flex_none().child(label));
            if active.as_deref() == Some(label) {
                return row.child(self.editor(cx));
            }
            row.child(div().flex_1().min_w_0().truncate().child(text))
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    if !window.default_prevented() && this.edit.keydown(label, event) {
                        window.prevent_default();
                        cx.stop_propagation();
                        this.bind(index, window, cx);
                    }
                }))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, event, window, cx| {
                        window.prevent_default();
                        this.blur(cx);
                        focus.focus(window, cx);
                        if this.edit.dblclick(label, event) {
                            this.bind(index, window, cx);
                        }
                    }),
                )
        });
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .w_full()
            .text_sm()
            .text_color(colors.ink)
            .child(rename)
            .child(
                div()
                    .id("product")
                    .role(Role::List)
                    .aria_label("Product")
                    .w_full()
                    .p(gpui::px(5.))
                    .flex()
                    .flex_col()
                    .gap(gpui::px(1.))
                    .rounded_lg()
                    .bg(colors.surface_1)
                    .shadow_sm()
                    .children(fields),
            )
    }
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.profile {
            card(std::array::from_fn(|i| self.member_field(i, cx))).into_any_element()
        } else {
            self.product(cx).into_any_element()
        }
    }
}

pub(super) fn example(window: &mut Window, cx: &mut App, profile: bool) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let rows: &'static [Row] = if profile { &PROFILE } else { &PRODUCT };
        let values = Rc::new(RefCell::new(
            rows.iter()
                .map(|(_, value)| (*value).to_owned())
                .collect::<Vec<_>>(),
        ));
        let read = values.clone();
        let write = values.clone();
        let index = move |id: &str| {
            rows.iter()
                .position(|&(label, _)| label == id)
                .expect("known field")
        };
        let edit = create_inline_edit(
            Store::new(None, []),
            InlineEditOptions {
                key: ((), |editing| editing),
                value: Rc::new(move |id| read.borrow()[index(id)].clone()),
                commit: Rc::new(move |id, text, _, _| {
                    let text = text.trim();
                    if (profile && id == "Name" && text.is_empty())
                        || (id == "Price" && !valid_price(text))
                    {
                        return false;
                    }
                    write.borrow_mut()[index(id)] = text.to_owned();
                    true
                }),
                disabled: Some(Rc::new(|id| id == "SKU")),
            },
        );
        Rows {
            profile,
            rows,
            values,
            focus: if profile {
                vec![]
            } else {
                rows.iter()
                    .map(|_| cx.focus_handle().tab_stop(true))
                    .collect()
            },
            edit,
            input: None,
            blur: None,
            _change: None,
        }
    })
}
