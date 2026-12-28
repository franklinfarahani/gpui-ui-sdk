//! Expose the root's public keys to the page agent and keep payloads local.
use super::*;
use crate::agent::{Control, State};
use serde_json::{Value as Json, json};

impl ComboboxApi {
    fn check_agent_write(&self) -> Result<(), String> {
        if !self.editable() {
            return Err("Combobox is unavailable".into());
        }
        if self
            .parts
            .agent_choices_ready
            .as_ref()
            .is_some_and(|ready| !ready())
        {
            return Err("Combobox options are still loading".into());
        }
        Ok(())
    }

    fn agent_rows(&self) -> Vec<crate::lists::Row> {
        let data = self.data.borrow();
        let items = if self.get_query().trim().is_empty() {
            data.empty_items.as_ref().unwrap_or(&data.items)
        } else {
            &data.items
        };
        crate::lists::flatten_data(items, |v| self.options.control.to_key(v))
            .into_iter()
            .filter(|row| !row.pinned)
            .collect()
    }
}
impl Control for ComboboxApi {
    fn name(&self) -> (&str, &str) {
        (
            "combobox",
            if self.popup_editor() {
                self.trigger_label().map_or("", AsRef::as_ref)
            } else {
                self.options.label.as_deref().unwrap_or_default()
            },
        )
    }
    fn choice_marks(&self, cx: &App) -> Vec<(Json, String)> {
        let Some(confirm) = &self.parts.agent_item_confirmation else {
            return Vec::new();
        };
        // A filtered-out selection can still be released by clear or a
        // replacement. Prefer the current row when its payload has changed.
        let mut held = self
            .selected
            .values()
            .iter()
            .map(|value| (self.options.control.to_key(value), value))
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut marks = Vec::new();
        for row in self
            .list
            .read(cx)
            .visible_rows()
            .iter()
            .filter(|row| !row.pinned)
        {
            let selected = held.remove(&row.key).is_some();
            if (selected || !row.disabled)
                && let Some(prompt) = confirm(&row.value)
            {
                marks.push((json!(row.key), prompt.to_string()));
            }
        }
        for (key, value) in held {
            if let Some(prompt) = confirm(value) {
                marks.push((json!(key), prompt.to_string()));
            }
        }
        marks
    }
    fn wants_choice_discovery(&self) -> bool {
        self.editable()
            && self
                .parts
                .agent_choices_ready
                .as_ref()
                .is_some_and(|ready| !self.is_open() || !ready())
    }
    fn begin_choice_discovery(
        &self,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<crate::agent::ChoiceDiscovery, String> {
        let ready = self
            .parts
            .agent_choices_ready
            .clone()
            .ok_or("No authored option inspection")?;
        if self.is_open() {
            // Only wait for the metadata. The user owns this popup.
            return Ok(crate::agent::ChoiceDiscovery::new(|_, _| {}).when_ready(move || ready()));
        }
        if !self.editable() {
            return Err("Combobox is unavailable".into());
        }
        // Inspection must not move the user's highlight.
        self.agent_inspecting.set(true);
        self.popup.set_open(true, Default::default(), window, cx);
        if !self.is_open() {
            self.agent_inspecting.set(false);
            return Err("The list stayed closed".into());
        }
        let popup = self.popup.clone();
        let inspecting = self.agent_inspecting.clone();
        Ok(crate::agent::ChoiceDiscovery::new(move |window, cx| {
            popup.set_open(false, Default::default(), window, cx);
            inspecting.set(false);
            window.refresh();
        })
        .when_ready(move || ready()))
    }

    fn inspect(&self) -> State {
        let keys = self
            .selected
            .values()
            .iter()
            .map(|v| json!(self.options.control.to_key(v).as_str()))
            .collect::<Vec<_>>();
        let mut state = State {
            value: if self.options.multiple {
                Json::Array(keys)
            } else {
                keys.into_iter().next().unwrap_or_default()
            },
            ..Default::default()
        };
        let rows = self.agent_rows();
        let labels = rows
            .iter()
            .map(|row| {
                (
                    json!(row.key.as_str()),
                    self.options
                        .control
                        .label(&row.value, || Some(row.label.clone()))
                        .unwrap_or_default()
                        .to_string(),
                )
            })
            .collect::<Vec<_>>();
        state.items = labels.iter().map(|(_, label)| label.clone()).collect();
        state.choice_labels = Some(labels);
        state.properties.insert(
            "disabledItems".into(),
            json!(
                rows.iter()
                    .filter(|r| r.disabled)
                    .map(|r| r.key.as_str())
                    .collect::<Vec<_>>()
            ),
        );
        state
            .properties
            .insert("multiple".into(), json!(self.options.multiple));
        state.properties.insert(
            "open".into(),
            json!(self.is_open() && !self.agent_inspecting.get()),
        );
        state
            .properties
            .insert("query".into(), json!(self.get_query().as_str()));
        state
            .properties
            .insert("disabled".into(), json!(self.is_disabled()));
        state
            .properties
            .insert("readOnly".into(), json!(self.options.read_only));
        if self.editable() {
            state
                .actions
                .extend(["setValue", "setQuery", "clear", "open", "close"]);
        }
        state
    }
    fn restore(&mut self, value: &Json, cx: &mut Context<Self>) -> Result<(), String> {
        self.check_agent_write()?;
        let keys = match (self.options.multiple, value) {
            (true, Json::Array(keys)) => keys.as_slice(),
            (false, Json::Null) => &[],
            (false, Json::String(_)) => std::slice::from_ref(value),
            _ => return Err("Expected saved Combobox keys".into()),
        };
        let mut rows = self.agent_rows();
        if self.get_query().trim().is_empty() && self.options.empty_items.is_some() {
            rows.extend(crate::lists::flatten_data(&self.options.items, |value| {
                self.options.control.to_key(value)
            }));
        }
        let mut seen = std::collections::HashSet::new();
        let mut values = Vec::with_capacity(keys.len());
        for key in keys {
            let key = key.as_str().ok_or("Expected a saved option key")?;
            if !seen.insert(key) {
                return Err("Duplicate saved option key".into());
            }
            // Agent confirmation metadata comes from the visible rows and held values.
            // Do not restore a choice whose mark could not be inspected.
            if self.parts.agent_item_confirmation.is_some()
                && !self
                    .list
                    .read(cx)
                    .visible_rows()
                    .iter()
                    .any(|row| row.key == key && !row.pinned)
                && !self
                    .selected
                    .values()
                    .iter()
                    .any(|value| self.options.control.to_key(value) == key)
            {
                return Err("Cannot verify a hidden option".into());
            }
            let value = match rows.iter().find(|row| row.key == key) {
                Some(row) if row.disabled => return Err("Cannot restore a disabled option".into()),
                Some(row) => row.value.clone(),
                // Without a row, the application cannot evaluate an item's confirmation policy.
                None if self.parts.agent_item_confirmation.is_some() => {
                    return Err("Cannot verify a missing option".into());
                }
                None => Value::restored(key.to_owned().into()),
            };
            values.push(value);
        }
        let next = if self.options.multiple {
            ComboboxSelection::Multiple(values)
        } else {
            ComboboxSelection::Single(values.pop())
        };
        let how = ComboboxChangeOptions {
            reason: Some(ComboboxValueChangeReason::Restore),
            event: None,
        };
        if self.inspect().value == *value || self.set_value(next, how, cx) {
            Ok(())
        } else {
            Err("Combobox declined the restored value".into())
        }
    }
    fn apply(&mut self, action: &str, args: &[Json], cx: &mut Context<Self>) -> Result<(), String> {
        self.check_agent_write()?;
        let rows = self.agent_rows();
        let read = |value: &Json| {
            let numeric;
            let key = if let Some(key) = value.as_str() {
                key
            } else if let Some(number) = value.as_number() {
                numeric = number.to_string();
                &numeric
            } else {
                return Err("Expected an option key or label".to_string());
            };
            if let Some(held) = self
                .selected
                .values()
                .iter()
                .find(|v| self.options.control.to_key(v) == key)
            {
                return Ok(held.clone());
            }
            let row = if let Some(row) = rows.iter().find(|row| row.key == key) {
                Some(row)
            } else {
                let label = crate::fold(key);
                let mut matches = rows.iter().filter(|row| {
                    self.options
                        .control
                        .label(&row.value, || Some(row.label.clone()))
                        .is_some_and(|text| crate::fold(&text) == label)
                });
                let first = matches.next();
                if matches.next().is_some() {
                    return Err("Ambiguous option label".into());
                }
                first
            };
            match row {
                Some(row) if !row.disabled => {
                    if self.dirty.get()
                        && !self
                            .list
                            .read(cx)
                            .visible_rows()
                            .iter()
                            .any(|visible| visible.key == row.key)
                    {
                        return Err(format!("{key:?} is not shown for the current query"));
                    }
                    Ok(row.value.clone())
                }
                None if self.options.allow_custom_value && !key.trim().is_empty() => {
                    Ok(SharedString::new(key).into())
                }
                _ => Err("Unknown or disabled option".into()),
            }
        };
        let next = match (action, args, self.options.multiple) {
            ("clear", [], true) => ComboboxSelection::Multiple(Vec::new()),
            ("clear", [], false) | ("setValue", [Json::Null], false) => {
                ComboboxSelection::Single(None)
            }
            ("setValue", [key], false) => ComboboxSelection::Single(Some(read(key)?)),
            ("setValue", [Json::Array(keys)], true) => {
                ComboboxSelection::Multiple(keys.iter().map(read).collect::<Result<_, _>>()?)
            }
            _ => {
                return Err(
                    "Expected a choice key, an array of keys in multiple mode, or clear".into(),
                );
            }
        };
        let current = self.selected.values();
        if current.len() == next.values().len()
            && current
                .iter()
                .zip(next.values())
                .all(|(a, b)| self.options.control.equal(a, b))
        {
            return Ok(());
        }
        if self.set_value(next, Default::default(), cx) {
            Ok(())
        } else {
            Err("Combobox declined the change".into())
        }
    }
    fn apply_in(
        &mut self,
        action: &str,
        args: &[Json],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        match (action, args) {
            ("setQuery", [Json::String(query)]) => {
                if query != self.get_query().as_str()
                    && !self.set_query(query.clone(), Default::default(), window, cx)
                {
                    return Err("Combobox declined the query".into());
                }
            }
            ("open" | "close", []) => {
                let open = action == "open";
                if open != self.is_open() && !self.set_open(open, Default::default(), window, cx) {
                    return Err("Combobox declined the change".into());
                }
            }
            _ => self.apply(action, args, cx)?,
        }
        Ok(None)
    }
}
