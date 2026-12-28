// Adapted from UI SDK's inline-edit and inline-edit-files examples (Apache-2.0).
use super::{
    inline_edit_files::{FILES, file, folder},
    spatial_examples,
};
use crate::shared::styles;
use gpui::{
    App, Context, Entity, EntityInputHandler, Focusable, KeyDownEvent, MouseButton, Render, Role,
    Subscription, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, RovingFocusItem, create_roving_focus},
    kernel::{Parts, Store, commit},
    lists::{
        EditorMode, InlineEdit, InlineEditKey, InlineEditOptions, InlineEditReason,
        create_inline_edit,
    },
    text::{TextChanged, TextInput, Typeahead, create_typeahead, is_typeahead_key},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const MIXES: [(&str, &str); 4] = [
    ("a", "Morning run"),
    ("b", "Deep focus"),
    ("c", "Road trip"),
    ("d", "Rainy Sunday"),
];

struct Editor {
    input: Entity<TextInput>,
    _change: Subscription,
    _blur: Subscription,
}

struct Names {
    files: bool,
    names: Rc<RefCell<Vec<String>>>,
    error: Rc<RefCell<Option<String>>>,
    roving: RovingFocus<usize>,
    _bindings: Vec<Subscription>,
    typeahead: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
    edit: InlineEdit,
    editor: Option<Editor>,
}

impl Names {
    fn bind(&mut self, item: &RovingFocusItem<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.error.take();
        let label = if self.files {
            "File name"
        } else {
            "Playlist name"
        };
        let draft = self.edit.draft().expect("started editing a list item");
        let input = cx.new(|cx| TextInput::new(label, window, cx).with_default_value(draft));
        let handle = input.read(cx).focus_handle(cx);
        let id = input.entity_id();
        let blur = cx.on_blur(&handle, window, move |this, _, cx| {
            if this
                .editor
                .as_ref()
                .is_some_and(|editor| editor.input.entity_id() == id)
            {
                this.blur(cx);
            }
        });
        let change = cx.subscribe(&input, |this, _, _: &TextChanged, cx| {
            if this.error.take().is_some() {
                cx.notify();
            }
        });
        let selection =
            self.edit
                .bind_input(handle, Some(item.el.focus().clone()), None, window, cx);
        if selection.is_some_and(|range| !range.is_empty()) {
            input.update(cx, |input, cx| {
                if self.files
                    && let Some((base, _)) = input.value().rsplit_once('.')
                    && !base.is_empty()
                {
                    input.set_selected_text_range(0..base.encode_utf16().count(), window, cx);
                } else {
                    input.select_all(window, cx);
                }
            });
        }
        self.editor = Some(Editor {
            input,
            _change: change,
            _blur: blur,
        });
        cx.notify();
    }

    fn blur(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        self.edit.set_text(editor.input.read(cx).value());
        if self.edit.end(InlineEditReason::FocusOut, None) {
            self.editor = None;
        } else if self.files {
            self.edit.cancel();
            self.editor = None;
        }
        cx.notify();
    }

    fn input_keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let input = editor.input.read(cx);
        self.edit.set_text(input.value());
        let mode = EditorMode {
            multiline: false,
            composing: input.is_composing(),
        };
        match self.edit.input_keydown(event, mode, window, cx) {
            InlineEditKey::Ignored => return,
            InlineEditKey::Rejected => {}
            InlineEditKey::Cancelled | InlineEditKey::Saved(_) => self.editor = None,
        }
        cx.notify();
    }

    fn keydown(
        &mut self,
        item: &RovingFocusItem<usize>,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.default_prevented() || !item.el.focus().is_focused(window) {
            return;
        }
        let key = &event.keystroke;
        if (!self.files || matches!(key.key.as_str(), "enter" | "f2"))
            && self.edit.keydown(item.key.clone(), event)
        {
            window.prevent_default();
            cx.stop_propagation();
            self.bind(item, window, cx);
        } else if self
            .roving
            .keydown(event, item.el.focus(), false, window, cx)
            .is_some()
        {
            cx.notify();
        } else if self.files && is_typeahead_key(event) {
            window.prevent_default();
            cx.stop_propagation();
            let glyph = key.key_char.as_deref().unwrap_or(&key.key);
            let ch = if glyph == "space" {
                ' '
            } else {
                glyph.chars().next().expect("typeahead character")
            };
            let next = self.typeahead.search(
                &self.names.borrow(),
                Some(*item.props),
                ch,
                (self.elapsed)(),
            );
            if let Some(index) = next {
                self.roving.focus(Some(FILES[index].0.into()), window, cx);
                cx.notify();
            }
        }
    }
}

impl Render for Names {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.roving.check();
        let colors = styles::colors();
        let active = self.edit.editing();
        let narrow = window.viewport_size().width < px(416.);
        let list = div()
            .id("names")
            .role(Role::List)
            .aria_label(if self.files { "Files" } else { "Playlists" })
            .w_full()
            .flex()
            .flex_col()
            .gap(px(1.))
            .text_sm()
            .text_color(colors.ink)
            .when(!self.files, |list| {
                list.p(px(5.)).bg(colors.surface_1).rounded_lg().shadow_sm()
            })
            .children(self.roving.items().into_iter().map(|item| {
                let index = *item.props;
                let name = self.names.borrow()[index].clone();
                let selector = format!(
                    "{}-{}",
                    if self.files { "file" } else { "playlist" },
                    item.key
                );
                let stop = self.roving.tab_index(&item) == 0;
                let mut row = div()
                    .id(item.key.clone())
                    .debug_selector(move || selector.clone())
                    .role(Role::ListItem)
                    .aria_label(name.clone())
                    .track_focus(&item.el.focus().clone().tab_stop(stop))
                    .tab_stop(stop)
                    .flex()
                    .items_center()
                    .when(!self.files, |row| row.px_3())
                    .h(px(if self.files { 40. } else { 36. }))
                    .rounded_md()
                    .hover(move |row| row.bg(colors.tint))
                    .focus(move |row| row.bg(colors.tint).border_1().border_color(colors.ink));
                let mut content = div().flex_1().min_w_0();
                let editing = active.as_ref() == Some(&item.key);
                if editing {
                    let editor = self.editor.as_ref().expect("active input");
                    let error = self.error.borrow().clone();
                    content = content
                        .bg(colors.surface_1)
                        .rounded_md()
                        .border_1()
                        .border_color(if error.is_some() {
                            colors.danger
                        } else {
                            colors.ink
                        })
                        .px_2()
                        .py_1()
                        .child(editor.input.clone())
                        .capture_key_down(cx.listener(Self::input_keydown));
                    if let Some(error) = error {
                        row = row.relative().child(gpui::deferred(
                            div()
                                .absolute()
                                .left(px(32.))
                                .max_w(window.viewport_size().width.min(px(480.)) - px(56.))
                                .when(index + 1 < FILES.len(), |el| el.top(px(36.)))
                                .when(index + 1 == FILES.len(), |el| el.bottom(px(36.)))
                                .id("error")
                                .role(Role::Alert)
                                .aria_label(error.clone())
                                .bg(colors.surface_1.blend(gpui::Rgba {
                                    a: 0.06,
                                    ..colors.danger
                                }))
                                .border_1()
                                .border_color(colors.danger)
                                .text_color(colors.danger)
                                .text_size(px(13.))
                                .rounded_md()
                                .py_1()
                                .px_2()
                                .child(error),
                        ));
                    }
                } else {
                    content = content.truncate().child(name.clone());
                    let target = item.clone();
                    row = row
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event, window, cx| {
                                window.prevent_default();
                                this.blur(cx);
                                this.roving.focus(Some(target.key.clone()), window, cx);
                                if this.edit.dblclick(target.key.clone(), event) {
                                    this.bind(&target, window, cx);
                                }
                                cx.notify();
                            }),
                        )
                        .on_key_down(cx.listener(move |this, event, window, cx| {
                            this.keydown(&item, event, window, cx)
                        }));
                }
                if self.files {
                    row.child(file(index, &name, narrow, content))
                } else {
                    row.child(content)
                }
            }));
        if self.files {
            folder(list).into_any_element()
        } else {
            list.into_any_element()
        }
    }
}

pub(super) fn example(window: &mut Window, cx: &mut App, files: bool) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let rows: Vec<_> = if files {
            FILES.iter().map(|&(id, name, _, _)| (id, name)).collect()
        } else {
            MIXES.to_vec()
        };
        let names = Rc::new(RefCell::new(
            rows.iter()
                .map(|&(_, name)| name.to_owned())
                .collect::<Vec<_>>(),
        ));
        let error = Rc::new(RefCell::new(None));
        let slot = if files { "file" } else { "item" };
        let roving = create_roving_focus(spatial_examples::options(slot));
        let parts = Parts::default();
        let bindings = rows
            .iter()
            .enumerate()
            .map(|(index, &(id, _))| {
                let part = parts.ensure(slot, &id.into(), cx);
                commit(&part, Rc::new(index));
                roving.bind(part, window, cx)
            })
            .collect();
        let read = names.clone();
        let write = names.clone();
        let alert = error.clone();
        let index = move |id: &str| rows.iter().position(|row| row.0 == id).expect("bound row");
        let lookup = index.clone();
        let edit = create_inline_edit(
            Store::new(None, []),
            InlineEditOptions {
                key: ((), |editing| editing),
                disabled: None,
                value: Rc::new(move |id| read.borrow()[lookup(id)].clone()),
                commit: Rc::new(move |id, text, _, _| {
                    let name = text.trim();
                    let at = index(id);
                    let mut names = write.borrow_mut();
                    if name.is_empty() {
                        if files {
                            alert.replace(Some("A file needs a name.".to_owned()));
                        }
                        return false;
                    }
                    if files {
                        let folded = name.to_lowercase();
                        if names
                            .iter()
                            .enumerate()
                            .any(|(i, other)| i != at && other.to_lowercase() == folded)
                        {
                            alert.replace(Some(format!("There's already a file named {name}.")));
                            return false;
                        }
                    }
                    names[at] = name.to_owned();
                    true
                }),
            },
        );
        let executor = cx.background_executor().clone();
        let start = executor.now();
        Names {
            files,
            names,
            error,
            roving,
            _bindings: bindings,
            typeahead: create_typeahead(None),
            elapsed: Box::new(move || executor.now().duration_since(start)),
            edit,
            editor: None,
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, focused, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn playlist_typing_replaces_the_selected_name_and_enter_saves(cx: &mut TestAppContext) {
        let view = mount("behaviors/inline-edit", cx);
        click("playlist-a", view);
        press("a", view);
        assert_eq!(focused(view)["label"], "Playlist name");
        view.simulate_input("fter work");
        press("enter", view);
        assert_eq!(focused(view)["label"], "after work");
        press("enter", view);
        view.simulate_input("Evening");
        click("playlist-b", view);
        assert!(
            nodes("ListItem", view)
                .iter()
                .any(|row| row["label"] == "Evening")
        );
    }
}
