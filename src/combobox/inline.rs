use super::*;

impl ComboboxApi {
    // Inline completion shows a value while the user's shorter query still
    // filters the list. An owner can acknowledge that value or replace it.
    pub(super) fn complete_input(
        &mut self,
        text: SharedString,
        how: ChangeOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let can_complete = self.options.inline_complete
            && self.source.is_none()
            && !text.is_empty()
            && self.input.editor().is_some_and(|editor| {
                let editor = editor.read(cx);
                editor.inserted_at_end() && !editor.is_composing()
            });
        if can_complete && let Some((label, start)) = self.prefix_match(&text, cx) {
            let value = SharedString::from(format!("{text}{}", &label[start..]));
            return self.fill_inline(text.clone(), value, text.len(), how, window, cx);
        }
        self.search(text, how, window, cx)
    }

    // A connected native loader starts with the previous page until the new
    // request is issued. Only complete against the current query's response.
    pub(super) fn refresh_completion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.get_query();
        if !self.is_open()
            || text.is_empty()
            || !self.options.inline_complete
            || !self.input.editor().is_some_and(|editor| {
                let editor = editor.read(cx);
                !editor.is_composing() && (editor.has_preview() || editor.inserted_at_end())
            })
        {
            return;
        }
        if let Some((label, start)) = self.prefix_match(&text, cx) {
            let value = SharedString::from(format!("{text}{}", &label[start..]));
            self.fill_inline(
                text.clone(),
                value,
                text.len(),
                ChangeOptions {
                    reason: Some(ChangeReason::InputChange),
                    event: None,
                },
                window,
                cx,
            );
        } else {
            self.clear_completion(cx);
        }
    }

    fn prefix_match(&self, text: &str, cx: &App) -> Option<(SharedString, usize)> {
        self.list
            .read(cx)
            .visible_rows()
            .iter()
            .filter(|row| !row.disabled)
            .find_map(|row| prefix_end(&row.label, text).map(|end| (row.label.clone(), end)))
    }

    pub(super) fn fill_navigation(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.options.inline_complete
            || !self.is_open()
            || !matches!(
                event.keystroke.key.as_str(),
                "down" | "up" | "pageup" | "pagedown"
            )
        {
            return;
        }
        let Some(key) = self.highlight.borrow().clone() else {
            return;
        };
        let rows = self.list.read(cx).visible_rows();
        let Some(row) = rows.iter().find(|row| row.key == key && !row.disabled) else {
            return;
        };
        let typed = self.query.borrow().clone();
        let start = if typed.is_empty() {
            0
        } else {
            prefix_end(&row.label, &typed).unwrap_or(row.label.len())
        };
        self.fill_inline(
            typed,
            row.label.clone(),
            start,
            ChangeOptions {
                reason: Some(ChangeReason::ListNavigation),
                event: Some(InputEvent::Key(event.clone())),
            },
            window,
            cx,
        );
    }

    fn fill_inline(
        &mut self,
        typed: SharedString,
        value: SharedString,
        start: usize,
        how: ChangeOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if value != self.input_value()
            && self.notify_query(&value, None, false, how.resolve(ChangeReason::InputChange))
        {
            return false;
        }
        let changed = *self.query.borrow() != typed;
        self.query.replace(typed.clone());
        self.inline_value = (typed != value || self.options.query.is_some()).then(|| value.clone());
        if let Some(input) = self.input.editor() {
            input.update(cx, |input, cx| {
                input.show_completion(&typed, &value, start, cx)
            });
        }
        if changed {
            self.refresh_query_list(true, window, cx);
            self.schedule_result_announcement(cx);
        }
        cx.notify();
        true
    }

    pub(super) fn clear_completion(&mut self, cx: &mut App) {
        if self.inline_value.take().is_some()
            && let Some(editor) = self.input.editor()
        {
            editor.update(cx, |input, _| input.discard_preview());
        }
    }

    pub(super) fn inline_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.keystroke.modifiers.modified() || !self.options.inline_complete {
            return false;
        }
        let Some(value) = self.inline_value.clone() else {
            return false;
        };
        let query = self.query.borrow().clone();
        match event.keystroke.key.as_str() {
            "right" | "end" => {
                if self.options.query.is_none() || self.options.query.as_ref() == Some(&value) {
                    self.inline_value.take();
                    if let Some(input) = self.input.editor() {
                        input.update(cx, |input, cx| input.accept_preview(cx));
                    }
                    self.query.replace(value);
                    self.refresh_query_list(true, window, cx);
                } else {
                    self.clear_completion(cx);
                }
                cx.notify();
            }
            "escape" if self.is_open() => {
                self.change_query(
                    query,
                    QueryWrite::Search,
                    ChangeOptions {
                        reason: Some(ChangeReason::EscapeKey),
                        event: Some(InputEvent::Key(event.clone())),
                    },
                    window,
                    cx,
                );
                return false;
            }
            _ => return false,
        }
        window.prevent_default();
        cx.stop_propagation();
        true
    }
}

pub(super) fn prefix_end(label: &str, query: &str) -> Option<usize> {
    crate::text::match_ranges(label, query, crate::text::MatchMode::StartsWith)
        .into_iter()
        .next()
        .filter(|range| range.start == 0)
        .map(|range| range.end)
}
