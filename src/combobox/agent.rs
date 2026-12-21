//! Expose the root's public keys to the page agent and keep payloads local.
use super::*;
use crate::agent::{Control, State};
use serde_json::{Value as Json, json};

impl ComboboxApi {
    fn agent_rows(&self) -> Vec<crate::lists::Row> {
        crate::lists::flatten_data(&self.data.borrow().items, |v| {
            self.options.control.to_key(v)
        })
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
        state
            .properties
            .insert("open".into(), json!(self.is_open()));
        state
            .properties
            .insert("query".into(), json!(self.get_query().as_str()));
        state
            .properties
            .insert("disabled".into(), json!(self.is_disabled()));
        state
            .properties
            .insert("readOnly".into(), json!(self.options.read_only));
        if !self.is_disabled() && !self.options.read_only {
            state.actions.extend(["setValue", "clear", "open", "close"]);
        }
        state
    }
    fn apply(&mut self, action: &str, args: &[Json], cx: &mut Context<Self>) -> Result<(), String> {
        if self.is_disabled() || self.options.read_only {
            return Err("Combobox is unavailable".into());
        }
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
                let mut matches = rows
                    .iter()
                    .filter(|row| crate::fold(&value_label(&self.options, &row.value)) == label);
                let first = matches.next();
                if matches.next().is_some() {
                    return Err("Ambiguous option label".into());
                }
                first
            };
            match row {
                Some(row) if !row.disabled => Ok(row.value.clone()),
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
