use crate::shared::{log, styles};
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
    title: &'static str,
    rows: &'static [Row],
    values: Rc<RefCell<Vec<String>>>,
    focus: Vec<FocusHandle>,
    edit: InlineEdit,
    input: Option<EditControl>,
    blur: Option<Subscription>,
    multiline: bool,
    invalid: bool,
}

enum EditControl {
    Single(Entity<TextInput>),
    Multi(Entity<Textarea>),
}

impl EditControl {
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
        self.invalid = false;
        let label = self.rows[index].0;
        let Some(draft) = self.edit.draft() else {
            return;
        };
        let select = !draft.initial_selection().is_empty();
        let (input, focus) = if self.multiline && label == "About" {
            let input = cx.new(|cx| {
                Textarea::new(
                    TextareaOptions {
                        label: label.into(),
                        default_value: draft.text.clone(),
                        ..Default::default()
                    },
                    cx,
                )
            });
            if select {
                input.update(cx, |input, cx| input.select_all(window, cx));
            }
            let focus = input.read(cx).focus_handle(cx);
            (EditControl::Multi(input), focus)
        } else {
            let input =
                cx.new(|cx| TextInput::new(label, window, cx).with_default_value(&draft.text));
            if select {
                input.update(cx, |input, cx| input.select_all(window, cx));
            }
            let focus = input.read(cx).focus_handle(cx);
            (EditControl::Single(input), focus)
        };
        let _ = self.edit.bind_input(
            focus.clone(),
            Some(self.focus[index].clone()),
            None,
            window,
            cx,
        );
        self.input = Some(input);
        self.blur = Some(cx.on_blur(&focus, window, |view, _, cx| {
            if view.edit.editing().is_none() {
                return;
            }
            if let Some(input) = &view.input {
                view.edit.set_text(input.value(cx).0);
            }
            if view.edit.end(InlineEditReason::FocusOut, None) {
                view.input = None;
            } else if view.title == "Files" {
                view.edit.cancel();
                view.input = None;
            } else {
                view.invalid = true;
            }
            cx.notify();
        }));
        cx.notify();
    }
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        div()
            .flex()
            .when(self.title == "Prices", |grid| grid.flex_wrap())
            .when(self.title != "Prices", |list| list.flex_col())
            .gap_2()
            .children(self.rows.iter().enumerate().map(|(index, &(label, _))| {
                let editor = self.edit.draft().filter(|draft| draft.id == label);
                let value = self.values.borrow()[index].clone();
                let focus = self.focus[index].clone();
                let weak = cx.weak_entity();
                let edit = cx.weak_entity();
                let start = cx.weak_entity();
                let multiline = self.multiline && label == "About";
                let mut row = div()
                    .id(label)
                    .flex()
                    .when(self.title == "Prices", |cell| cell.w(gpui::relative(0.48)))
                    .items_center()
                    .gap_2()
                    .child(div().w_24().child(label));
                if editor.is_some() {
                    let input = self.input.as_ref().expect("active editor").element();
                    row = row.child(
                        div()
                            .id("editor")
                            .border_1()
                            .border_color(if self.invalid {
                                gpui::rgb(0xb91c1c)
                            } else {
                                colors.line
                            })
                            .px_2()
                            .child(input)
                            .capture_key_down(move |event, window, cx| {
                                let _ = edit.update(cx, |view, cx| {
                                    let input = view.input.as_ref().expect("active editor");
                                    let (value, composing) = input.value(cx);
                                    view.edit.set_text(value);
                                    let result = view.edit.input_keydown(
                                        event,
                                        EditorMode {
                                            multiline,
                                            composing,
                                        },
                                        window,
                                        cx,
                                    );
                                    if matches!(
                                        result,
                                        InlineEditKey::Saved(_) | InlineEditKey::Cancelled
                                    ) {
                                        let next = if matches!(
                                            result,
                                            InlineEditKey::Saved(InlineEditReason::TabKey)
                                        ) {
                                            if event.keystroke.modifiers.shift {
                                                index.saturating_sub(1)
                                            } else {
                                                (index + 1).min(view.rows.len() - 1)
                                            }
                                        } else if view.title == "Prices"
                                            && result
                                                == InlineEditKey::Saved(InlineEditReason::EnterKey)
                                            && index + 2 < view.rows.len()
                                        {
                                            index + 2
                                        } else {
                                            index
                                        };
                                        view.focus[next].focus(window, cx);
                                        view.input = None;
                                        cx.notify();
                                    } else if result == InlineEditKey::Rejected {
                                        view.invalid = true;
                                        cx.notify();
                                        log(format!("{label} needs a valid value"));
                                    }
                                });
                            }),
                    );
                } else {
                    row = row.child(
                        div()
                            .id("value")
                            .debug_selector(move || label.to_owned())
                            .role(Role::Button)
                            .aria_label(format!("Edit {label}: {value}"))
                            .track_focus(&focus)
                            .tab_stop(label != "SKU")
                            .px_2()
                            .border_1()
                            .border_color(colors.line)
                            .child(value)
                            .on_key_down(move |event, window, cx| {
                                let _ = weak.update(cx, |view, cx| {
                                    let stroke = &event.keystroke;
                                    if view.title == "Files"
                                        && !stroke.modifiers.modified()
                                        && stroke.key.chars().count() == 1
                                    {
                                        let letter = stroke.key.to_lowercase();
                                        let values = view.values.borrow();
                                        if let Some(next) = (1..=values.len())
                                            .map(|offset| (index + offset) % values.len())
                                            .find(|&next| {
                                                values[next].to_lowercase().starts_with(&letter)
                                            })
                                        {
                                            view.focus[next].focus(window, cx);
                                        }
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    } else if view.edit.keydown(label, event) {
                                        window.prevent_default();
                                        cx.stop_propagation();
                                        view.bind(index, window, cx);
                                    }
                                });
                            })
                            .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                                focus.focus(window, cx);
                                let _ = edit.update(cx, |view, cx| {
                                    if view.edit.dblclick(label, event) {
                                        view.bind(index, window, cx);
                                    }
                                });
                            }),
                    );
                    if (self.title == "Product" && label == "Name") || self.title == "Profile" {
                        row = row.child(
                            styles::button(
                                Button::new().aria_label(format!("Edit {label}")),
                                false,
                            )
                            .child(if self.title == "Profile" {
                                "✎"
                            } else {
                                "Rename"
                            })
                            .on_click(move |_, window, cx| {
                                let _ = start.update(cx, |view, cx| {
                                    if view.edit.start(label, None, InlineEditReason::Imperative) {
                                        view.bind(index, window, cx);
                                    }
                                });
                            }),
                        );
                    }
                }
                row
            }))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        shared::LOGGED,
        tests::{click, focused, mount, press},
    };
    use gpui::TestAppContext;

    #[gpui::test]
    fn playlist_typing_replaces_the_selected_name_and_enter_saves(cx: &mut TestAppContext) {
        let view = mount("behaviors/inline-edit", cx);
        click("First playlist", view);
        press("a", view);
        assert_eq!(focused(view)["label"], "First playlist");
        view.simulate_input("fter work");
        press("enter", view);
        assert_eq!(LOGGED.take(), ["First playlist: after work"]);
        press("enter", view);
        view.simulate_input("Road trip");
        click("Second playlist", view);
        assert_eq!(LOGGED.take(), ["First playlist: Road trip"]);
    }
}

pub(super) fn example(
    window: &mut Window,
    cx: &mut App,
    title: &'static str,
    rows: &'static [Row],
    multiline: bool,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(title)
        .child(window.use_keyed_state(title, cx, |_, cx| {
            let values = Rc::new(RefCell::new(
                rows.iter()
                    .map(|(_, value)| (*value).to_owned())
                    .collect::<Vec<_>>(),
            ));
            let read = values.clone();
            let write = values.clone();
            let edit = create_inline_edit(
                Store::new(None, []),
                InlineEditOptions {
                    key: ((), |editing| editing),
                    value: Rc::new(move |id| {
                        read.borrow()[rows
                            .iter()
                            .position(|(label, _)| *label == id)
                            .expect("known row")]
                        .clone()
                    }),
                    commit: Rc::new(move |id, text, _, _| {
                        let index = rows
                            .iter()
                            .position(|(label, _)| *label == id)
                            .expect("known row");
                        let mut values = write.borrow_mut();
                        if text.trim().is_empty()
                            || (id.contains("Price")
                                && text
                                    .parse::<f64>()
                                    .map_or(true, |price| !price.is_finite() || price < 0.))
                            || (title == "Files"
                                && values
                                    .iter()
                                    .enumerate()
                                    .any(|(other, value)| other != index && value == text))
                        {
                            return false;
                        }
                        values[index] = text.to_owned();
                        log(format!("{id}: {text}"));
                        true
                    }),
                    disabled: Some(Rc::new(|id| id == "SKU")),
                },
            );
            Rows {
                title,
                rows,
                values,
                edit,
                focus: rows
                    .iter()
                    .map(|(label, _)| cx.focus_handle().tab_stop(*label != "SKU"))
                    .collect(),
                input: None,
                blur: None,
                multiline,
                invalid: false,
            }
        }))
}
