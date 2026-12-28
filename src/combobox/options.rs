//! Apply an owner's complete option set to an existing editor and popup.
use super::*;

impl ComboboxSelection {
    fn reshape(&mut self, multiple: bool) {
        match self {
            Self::Single(value) if multiple => {
                *self = Self::Multiple(value.take().into_iter().collect());
            }
            Self::Multiple(values) if !multiple => {
                *self = Self::Single(values.first().cloned());
            }
            _ => {}
        }
    }
}

impl ComboboxOptions {
    pub(super) fn prepare(&mut self) {
        self.control = ListControlOptions {
            item_to_value: self.item_to_value.clone(),
            item_to_label: self.item_to_label.clone(),
            is_item_equal_to_value: self.is_item_equal_to_value.clone(),
        };
    }
}

impl ComboboxController {
    // A handle obtained from the mounted API stays with that instance even
    // when the owner swaps the controller it supplied as an option.
    pub(crate) fn for_root(root: &Entity<Combobox>) -> Self {
        Self(Rc::new(RefCell::new(Some(root.downgrade()))))
    }

    fn reconnect(old: Option<&Self>, next: Option<&Self>, owner: WeakEntity<Combobox>) {
        if let (Some(old), Some(next)) = (old, next)
            && Rc::ptr_eq(&old.0, &next.0)
        {
            return;
        }
        if let Some(old) = old {
            old.0.borrow_mut().take_if(|current| *current == owner);
        }
        if let Some(next) = next {
            next.0.replace(Some(owner));
        }
    }
}

impl ComboboxApi {
    /// Replaces the options on a mounted root, preserving the editor and uncontrolled state.
    /// Supply the full option set, including any callbacks and controller to keep.
    /// An updated default selection applies on the next form reset.
    #[doc(alias = "setOptions")]
    pub fn set_options(
        &mut self,
        mut next: ComboboxOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        next.prepare();
        ComboboxController::reconnect(
            self.options.controller.as_ref(),
            next.controller.as_ref(),
            cx.weak_entity(),
        );

        let changed_mode = self.options.multiple != next.multiple;
        let changed_policy = self.options.auto_highlight != next.auto_highlight;
        let changed_status = self.options.status != next.status;
        let changed_items = !Rc::ptr_eq(&self.options.items, &next.items);
        let changed_value = next
            .value
            .as_ref()
            .is_some_and(|value| *value != self.selected);
        let was_open = self.is_open();
        if changed_mode {
            self.initial_selection.reshape(next.multiple);
            if next.value.is_none() {
                self.selected.reshape(next.multiple);
            }
        } else if let Some(value) = &next.default_value {
            self.initial_selection = value.clone();
        }
        if next.text_value
            && let Some(text) = &next.default_query
        {
            self.initial_text = text.clone();
        }

        if !next.open_on_focus {
            self.focus_watch.take();
        }
        if !next.inline_complete
            && self.options.inline_complete
            && let Some(editor) = self.input.editor()
        {
            editor.update(cx, |editor, cx| editor.clear_preview(cx));
        }

        // Install all dependencies before processing a controlled selection.
        // Its callback and its label must both come from the incoming options.
        if changed_mode || changed_items || !self.options.filter.same_filter(&next.filter) {
            self.select_all_highlighted = None;
            self.select_all_bounds.borrow_mut().clear();
        }
        self.data.replace(ComboboxData {
            items: next.items.clone(),
            empty_items: next.empty_items.clone(),
            wrap: next.r#loop,
        });
        self.filter.replace(next.filter.clone());
        self.list
            .update(cx, |list, _| list.set_control(next.control.clone()));
        #[cfg(debug_assertions)]
        self.popup.set_owner_debug(next.debug);
        self.options = next;
        if changed_items {
            self.fill_restored_selection();
        }
        if changed_mode && self.options.query.is_none() && !self.options.text_value {
            self.dirty.set(self.options.multiple);
            if !changed_value || self.options.multiple {
                self.query
                    .replace(selection_query(&self.options, &self.selected));
            }
        } else if changed_items && !changed_value {
            self.refresh_display_label();
        }

        self.sync(
            self.options.value.clone(),
            self.options.query.clone(),
            self.options.open,
            window,
            cx,
        );
        if self.is_open() {
            if was_open && changed_policy && self.highlight.borrow().is_none() {
                self.initial_highlight(None, window, cx);
            }
            if changed_status {
                self.schedule_result_announcement(cx);
            }
            if self
                .input
                .editor()
                .is_some_and(|editor| editor.read(cx).has_preview())
            {
                self.preview(false, window, cx);
            }
        }
    }
}
