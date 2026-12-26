// Adapted from UI SDK's composition-aware search example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, Subscription, Window, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    input::editor::{Textarea, TextareaOptions},
    label::Label,
    text::{EditorChange, TextEditorAdapter, text_field_adapter},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

struct Search {
    editor: Entity<Textarea>,
    wait: Rc<Cell<bool>>,
    _edits: Option<Subscription>,
}

impl Render for Search {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let wait = self.wait.clone();
        styles::stack()
            .child(
                Label::new()
                    .map(styles::check_label)
                    .child(
                        Checkbox::new()
                            .map(styles::checkbox)
                            .default_checked(true)
                            .on_checked_change(move |next, _, _, _| wait.set(*next == true.into()))
                            .child(
                                CheckboxIndicator::new()
                                    .map(styles::checkbox_indicator)
                                    .child(styles::check_icon()),
                            ),
                    )
                    .child("Wait for the input method"),
            )
            .child("Search")
            .child(self.editor.clone())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let editor = cx.new(|cx| {
            Textarea::new(
                TextareaOptions {
                    label: "Search".into(),
                    placeholder: "Type a city…".into(),
                    rows: 1,
                    ..Default::default()
                },
                cx,
            )
        });
        let adapter = Rc::new(text_field_adapter(&editor));
        let read = adapter.clone();
        let field = editor.downgrade();
        let wait = Rc::new(Cell::new(true));
        let condition = wait.clone();
        let last = RefCell::new(String::new());
        let edits = adapter.subscribe(
            Box::new(move |change, cx| {
                if !matches!(
                    change,
                    EditorChange::Input { .. } | EditorChange::CompositionEnd
                ) || (condition.get() && read.composing(cx))
                {
                    return;
                }
                let Some(field) = field.upgrade() else { return };
                let text = field.read(cx).value();
                if last.borrow().as_str() != text {
                    log(format!("Search “{text}”"));
                    last.replace(text.to_owned());
                }
            }),
            cx,
        );
        Search {
            editor,
            wait,
            _edits: edits,
        }
    })
}
