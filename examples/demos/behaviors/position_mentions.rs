// Adapted from UI SDK's anchored mentions example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyDownEvent, Render, Subscription, WeakEntity,
    Window, div, prelude::*,
};
use gpui_ui_sdk::{
    button::Button,
    input::editor::{Textarea, TextareaOptions},
    lists::ListFilter,
    text::{
        EditorChange, EditorContent, EditorReplaceOptions, TextEditorAdapter, TextRange, TextRect,
        text_field_adapter,
    },
    trigger_menu::{
        TriggerDefinition, TriggerMenu, TriggerMenuDataItem, TriggerMenuOptions, TriggerMenuParts,
    },
};
use std::rc::Rc;

// The menu follows an editor adapter. Use the marker's rectangle instead of
// the caret's rectangle so typing the name doesn't move the suggestion list.
struct MentionAnchor<T> {
    field: WeakEntity<Textarea>,
    editor: T,
}

impl<T: TextEditorAdapter> TextEditorAdapter for MentionAnchor<T> {
    fn element(&self, cx: &App) -> Option<FocusHandle> {
        self.editor.element(cx)
    }

    fn text_before(&self, length: usize, window: &Window, cx: &App) -> Option<(String, usize)> {
        self.editor.text_before(length, window, cx)
    }

    fn selection(&self, window: &Window, cx: &App) -> Option<TextRange> {
        self.editor.selection(window, cx)
    }

    fn rect_at(&self, offset: usize, cx: &App) -> Option<TextRect> {
        let field = self.field.upgrade()?;
        let text = field.read(cx).value().get(..offset)?;
        let marker = text
            .rfind('@')
            .filter(|&index| !text[index..].contains(char::is_whitespace));
        self.editor.rect_at(marker.unwrap_or(offset), cx)
    }

    fn replace(
        &self,
        range: TextRange,
        content: EditorContent,
        options: EditorReplaceOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.editor.replace(range, content, options, window, cx);
    }

    fn subscribe(
        &self,
        listener: Box<dyn FnMut(EditorChange, &mut App)>,
        cx: &mut App,
    ) -> Option<Subscription> {
        self.editor.subscribe(listener, cx)
    }

    fn composing(&self, cx: &App) -> bool {
        self.editor.composing(cx)
    }

    fn tokens(&self) -> bool {
        self.editor.tokens()
    }

    fn submit(&self, window: &mut Window, cx: &mut App) {
        self.editor.submit(window, cx);
    }
}

struct Mentions {
    editor: Entity<Textarea>,
    menu: Entity<TriggerMenu>,
    replies: Vec<String>,
}

impl Render for Mentions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.clone();
        let editor = self.editor.clone();
        let reply = cx.weak_entity();
        styles::stack()
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                if editor.read(cx).focus_handle(cx).is_focused(window)
                    && menu.update(cx, |menu, cx| menu.handle_key(&event.keystroke, cx))
                {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .child("Leo")
            .child(
                "The launch checklist is ready. Can someone from design look over the screenshots?",
            )
            .children(
                self.replies
                    .iter()
                    .cloned()
                    .map(|text| div().child("You").child(div().child(text))),
            )
            .child(self.editor.clone())
            .child(
                styles::button(Button::new(), false)
                    .child("Reply")
                    .on_click(move |_, window, cx| {
                        let _ = reply.update(cx, |this, cx| {
                            let text = this.editor.read(cx).value().trim().to_owned();
                            if !text.is_empty() {
                                this.replies.push(text);
                                this.editor
                                    .update(cx, |editor, cx| editor.clear(window, cx));
                                cx.notify();
                            }
                        });
                    }),
            )
            .child(self.menu.clone())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let editor = cx.new(|cx| {
            Textarea::new(
                TextareaOptions {
                    label: "Reply".into(),
                    placeholder: "Reply, or type @ to mention someone".into(),
                    ..Default::default()
                },
                cx,
            )
        });
        let focus = editor.read(cx).focus_handle(cx);
        let colors = styles::colors();
        let people = [
            ("maya", "Maya", "Design"),
            ("leo", "Leo", "Engineering"),
            ("priya", "Priya", "Marketing"),
            ("sam", "Sam", "Support"),
            ("nora", "Nora", "Sales"),
            ("omar", "Omar", "Finance"),
        ];
        let suggestions = people.map(|(key, name, team)| {
            let mut item = TriggerMenuDataItem::new(key, name);
            item.keywords.push(team.into());
            item
        });

        let mut rule = TriggerDefinition::new("@", Vec::from(suggestions));
        rule.filter = ListFilter::StartsWith;
        rule.max_visible = Some(5);
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "People",
                focus,
                TriggerMenuOptions {
                    triggers: vec![rule],
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(TriggerMenuParts {
                list: Rc::new(move || {
                    div()
                        .debug_selector(|| "mention-people".into())
                        .p_1()
                        .rounded_md()
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.paper)
                }),
                item: Rc::new(move |item, state| {
                    let team = people
                        .iter()
                        .find(|(id, _, _)| *id == item.value.as_ref())
                        .map(|(_, _, team)| *team);
                    div()
                        .rounded_sm()
                        .px_2()
                        .py_1()
                        .when(state.highlighted, |row| row.bg(colors.surface_2))
                        .child(item.label.clone())
                        .children(
                            team.map(|team| div().text_xs().text_color(colors.muted).child(team)),
                        )
                }),
                ..Default::default()
            });
            menu.follow_editor(
                Rc::new(MentionAnchor {
                    field: editor.downgrade(),
                    editor: text_field_adapter(&editor),
                }),
                window,
                cx,
            );
            menu
        });
        Mentions {
            editor,
            menu,
            replies: Vec::new(),
        }
    })
}
