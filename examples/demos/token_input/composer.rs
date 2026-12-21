use crate::shared::styles;
use gpui::{App, Context, Entity, Focusable, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    inputs::TokenSegment,
    text::Token,
    token_input::{TokenInput, TokenInputEditor, TokenInputValue},
    trigger_menu::{
        OnTriggerMenuSelect, TriggerDefinition, TriggerMenu, TriggerMenuDataItem,
        TriggerMenuOptions, TriggerMenuParts,
    },
};
use std::rc::Rc;

pub(super) fn draft() -> TokenInputValue {
    vec![
        TokenSegment::Text("Explain ".into()),
        TokenSegment::Token(Token {
            r#type: "file".into(),
            value: "src/routes.ts".into(),
            label: "routes.ts".into(),
            ..Default::default()
        }),
        TokenSegment::Text(" in two sentences.".into()),
    ]
}

pub(super) fn files() -> TriggerDefinition {
    let items = [
        ("src/app.tsx", "app.tsx"),
        ("src/routes.ts", "routes.ts"),
        ("src/styles.css", "styles.css"),
        ("README.md", "README.md"),
        ("package.json", "package.json"),
    ]
    .into_iter()
    .map(|(value, label)| {
        let mut item = TriggerMenuDataItem::new(value, label);
        if value.starts_with("src/") {
            item.keywords = vec!["src".into()];
        }
        item
    })
    .collect();
    let mut rule = TriggerDefinition::new("@", items);
    rule.r#type = "file".into();
    rule
}

struct Composer {
    editor: Entity<TokenInput>,
    menu: Entity<TriggerMenu>,
}

impl Render for Composer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.clone();
        let editor = self.editor.clone();
        let colors = styles::colors();
        div()
            .id("prompt-composer")
            .flex()
            .flex_col()
            .gap_2()
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                if editor.read(cx).focus_handle(cx).is_focused(window)
                    && menu.update(cx, |menu, cx| menu.handle_key(&event.keystroke, cx))
                {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .child("Prompt")
            .child(
                div()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .p_3()
                    .child(TokenInputEditor(self.editor.clone())),
            )
            .child(self.menu.clone())
    }
}

pub(super) fn show(
    editor: Entity<TokenInput>,
    triggers: Vec<TriggerDefinition>,
    on_select: Option<Rc<OnTriggerMenuSelect>>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let colors = styles::colors();
    let focus = editor.read(cx).focus_handle(cx);
    let menu = cx.new(|cx| {
        let mut menu = TriggerMenu::from_options(
            "Prompt suggestions",
            focus,
            TriggerMenuOptions {
                triggers,
                on_select,
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(TriggerMenuParts {
            list: Rc::new(move || {
                div()
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .shadow_lg()
            }),
            item: Rc::new(move |item, state| {
                div()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .text_color(colors.ink)
                    .when(state.highlighted, |row| row.bg(colors.surface_2))
                    .child(item.label.clone())
            }),
            empty: Rc::new(|_| div().px_2().child("No matches.")),
            ..Default::default()
        });
        menu.follow_token_editor(Some(&editor), cx);
        menu
    });
    cx.new(|_| Composer { editor, menu })
}
