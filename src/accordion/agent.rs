//! Agent binding for the native accordion root.

use super::*;
use crate::agent::{Control, State};
use gpui::Context;
use serde_json::{Value, json};

/// Connects a mounted accordion to the native agent registry.
#[derive(Debug)]
pub struct AccordionAgentBinding {
    label: SharedString,
    controller: AccordionController,
}

impl AccordionAgentBinding {
    /// Uses the controller configured on the accordion root.
    #[must_use]
    pub fn new(label: impl Into<SharedString>, controller: AccordionController) -> Self {
        Self {
            label: label.into(),
            controller,
        }
    }
}

impl AccordionApi {
    fn agent_choices(&self) -> Vec<(SharedString, SharedString, bool)> {
        let mut triggers = self.context.parts().all("trigger");
        crate::kernel::in_document_order(&mut triggers);
        triggers
            .into_iter()
            .map(|part| {
                let key = part.key().clone();
                let label = part.accessible_text.borrow();
                let label = if label.is_empty() {
                    key.clone()
                } else {
                    label.clone()
                };
                let disabled = self.item_disabled(&key)
                    || part
                        .props::<AccordionTriggerProps>()
                        .is_some_and(|props| props.disabled);
                (key, label, disabled)
            })
            .collect()
    }
}

impl Control for AccordionAgentBinding {
    fn name(&self) -> (&str, &str) {
        ("accordion", &self.label)
    }

    fn inspect(&self) -> State {
        let Some(api) = self.controller.0.instance() else {
            return State::default();
        };
        let options = api.api().options();
        let disabled = options.disabled || options.form_disabled;
        let choices = api.agent_choices();
        let mut state = State {
            value: json!(api.get_value()),
            choice_labels: Some(
                choices
                    .iter()
                    .map(|(key, label, _)| (json!(key), label.to_string()))
                    .collect(),
            ),
            items: choices
                .iter()
                .map(|(_, label, _)| label.to_string())
                .collect(),
            ..Default::default()
        };
        state.properties.insert("disabled".into(), disabled.into());
        state
            .properties
            .insert("multiple".into(), options.multiple.into());
        state.properties.insert(
            "disabledItems".into(),
            json!(
                choices
                    .iter()
                    .filter_map(|(key, _, disabled)| disabled.then_some(key))
                    .collect::<Vec<_>>()
            ),
        );
        if !disabled {
            state
                .actions
                .extend(["setValue", "open", "close", "toggle"]);
            if options.multiple {
                state.actions.push("openAll");
            }
            if options.multiple || options.collapsible {
                state.actions.push("closeAll");
            }
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let api = self
            .controller
            .0
            .instance()
            .ok_or("The accordion is unmounted")?;
        let options = api.api().options();
        if options.disabled || options.form_disabled {
            return Err("The accordion is disabled".into());
        }
        let choices = api.agent_choices();
        let key = |arg: &Value| {
            let name = arg.as_str().ok_or("Expected a section key or label")?;
            let item = choices
                .iter()
                .find(|(key, _, _)| key.as_ref() == name)
                .or_else(|| {
                    let folded = crate::fold(name);
                    let mut matches = choices
                        .iter()
                        .filter(|(_, label, _)| crate::fold(label) == folded);
                    let first = matches.next();
                    if matches.next().is_some() {
                        None
                    } else {
                        first
                    }
                })
                .ok_or("Unknown or ambiguous section")?;
            if item.2 {
                return Err("The section's trigger is disabled");
            }
            Ok(item.0.clone())
        };
        let how = AccordionChangeOptions::default();
        let current = api.get_value();
        let accepted = match (action, args) {
            ("open", [item]) => {
                let key = key(item)?;
                api.is_open(&key) || api.open(key, how, cx)
            }
            ("close", [item]) => {
                let key = key(item)?;
                !api.is_open(&key) || api.close(&key, how, cx)
            }
            ("toggle", [item]) => api.toggle(key(item)?, how, cx),
            ("setValue", [Value::Array(values)]) => {
                let next = values.iter().map(key).collect::<Result<Vec<_>, _>>()?;
                if !current.iter().all(|value| {
                    next.contains(value)
                        || !choices
                            .iter()
                            .any(|(key, _, disabled)| *disabled && key == value)
                }) {
                    return Err("The selection would close a disabled section".into());
                }
                current == next || api.set_value(next, how, cx)
            }
            ("openAll", []) if options.multiple => {
                let mut next = current.clone();
                for (key, _, disabled) in choices {
                    if !disabled && !next.contains(&key) {
                        next.push(key);
                    }
                }
                next == current || api.set_value(next, how, cx)
            }
            ("closeAll", []) if options.multiple || options.collapsible => {
                let next: Vec<_> = current
                    .iter()
                    .filter(|key| {
                        choices
                            .iter()
                            .any(|(value, _, disabled)| *disabled && value == *key)
                    })
                    .cloned()
                    .collect();
                next == current || api.set_value(next, how, cx)
            }
            _ => return Err("Unsupported accordion action".into()),
        };
        if accepted {
            cx.notify();
            Ok(())
        } else {
            Err("Accordion change was refused".into())
        }
    }
}
