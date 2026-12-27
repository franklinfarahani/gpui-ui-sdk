//! Agent operations for a menu attached to an editor. Keep editor text private.
use super::{TriggerMenu, WeakEntity, Window};
use crate::{
    agent::{Control, State},
    text::EditorContent,
};
use gpui::{App, Context};
use serde_json::{Value, json};

impl TriggerMenu {
    fn agent_edit(
        &mut self,
        action: &str,
        args: &[Value],
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let token_editor = self.token_editor.as_ref().and_then(WeakEntity::upgrade);
        let Some(token_editor) = token_editor else {
            let editor = self.external_editor.clone().ok_or("No editor attached")?;
            if editor.composing(cx) {
                return Err("Finish composing before editing".into());
            }
            let write = |window: &mut Window, cx: &mut App| -> Result<_, String> {
                if let Some(focus) = editor.element(cx) {
                    focus.focus(window, cx);
                }
                let snapshot = |window: &Window, cx: &App| {
                    let selection = editor.selection(window, cx)?;
                    let (text, 0) = editor.text_before(usize::MAX, window, cx)? else {
                        return None;
                    };
                    Some((text, selection.start..selection.end))
                };
                let (text, range) = snapshot(window, cx).ok_or("No insertion point")?;
                if !range.is_empty() {
                    return Err("No insertion point".into());
                }
                if let Some(content) = self.agent_text(action, args, &text, range.end)? {
                    let start = if action == "insert" {
                        self.matched().map_or(range.start, |matched| matched.start)
                    } else {
                        range.start
                    };
                    editor.replace(
                        (start..range.end).into(),
                        EditorContent::Text(content),
                        Default::default(),
                        window,
                        cx,
                    );
                }
                snapshot(window, cx).ok_or_else(|| "Editor unavailable".into())
            };
            let (text, range) = if let Some(window) = window {
                write(window, cx)?
            } else {
                self.external_window
                    .ok_or("No editor attached")?
                    .update(cx, |_, window, cx| write(window, cx))
                    .map_err(|_| "Editor window unavailable")??
            };
            self.sync_editor_without_opening(&text, range, self.anchor, cx);
            return self.finish_agent_edit(action, cx);
        };
        self.sync_token_editor(&token_editor, false, cx);
        let caret = self.editor_caret.ok_or("No insertion point")?;
        if let Some(text) = self.agent_text(action, args, &self.editor_text, caret)? {
            if !self.insert_in_token_editor(EditorContent::Text(text), cx) {
                return Err("The editor refused insertion".into());
            }
            self.sync_token_editor(&token_editor, false, cx);
        }
        self.finish_agent_edit(action, cx)
    }

    fn agent_text(
        &self,
        action: &str,
        args: &[Value],
        text: &str,
        caret: usize,
    ) -> Result<Option<String>, String> {
        match (action, args) {
            ("insert", [Value::String(text)]) => Ok(Some(text.clone())),
            ("open", []) => {
                let rule = self.rules.first().ok_or("No trigger configured")?;
                let found = super::find(text, caret, 0, &self.rules, &self.patterns);
                Ok(
                    (found.is_none_or(|(_, matched)| matched.trigger != rule.r#char))
                        .then(|| rule.r#char.to_string()),
                )
            }
            _ => Err("Expected open or insert with text".into()),
        }
    }

    fn finish_agent_edit(&mut self, action: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if action == "open" && !self.is_open() && !self.reopen(cx) {
            return Err("The menu stayed closed".into());
        }
        Ok(())
    }
}

impl Control for TriggerMenu {
    fn name(&self) -> (&str, &str) {
        ("trigger-menu", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State {
            actions: vec!["open", "close", "insert", "choose"],
            ..Default::default()
        };
        state
            .properties
            .insert("open".into(), json!(self.is_open()));
        if self.is_open() {
            let mut choices = Vec::new();
            for index in self.enabled() {
                let item = &self.suggestions()[index];
                choices.push((json!(item.value), item.label.to_string()));
                state.items.push(item.label.to_string());
            }
            state.choice_labels = Some(choices);
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match (action, args) {
            ("choose", [Value::String(value)]) if self.choose_value(value, cx) => Ok(()),
            ("close", []) => {
                self.dismiss(cx);
                if self.is_open() {
                    Err("Menu stayed open".into())
                } else {
                    Ok(())
                }
            }
            ("insert" | "open", _) => self.agent_edit(action, args, None, cx),
            _ => Err("No matching trigger menu action or suggestion".into()),
        }
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        if matches!(action, "open" | "insert") {
            self.agent_edit(action, args, Some(window), cx)?;
        } else {
            self.apply(action, args, cx)?;
        }
        Ok(None)
    }
}
