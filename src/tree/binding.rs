//! Connects Tree state to form and agent controls.

use super::*;
use crate::{
    agent::{Control as AgentControl, State},
    foundation::forms::{Control as FormControl, FormData},
    kernel::{ChangeSource, Press},
};
use gpui::{Bounds, Context, Pixels};
use serde_json::{Value as Json, json};

impl FormControl for PrimitiveInstance<TreeApi> {
    fn disabled(&self) -> bool {
        self.context.options().disabled
    }

    fn entries(&self, data: &mut FormData) {
        let options = self.context.options();
        let Some(name) = &options.name else {
            return;
        };
        // Populate the data cache even if no row has been mounted yet.
        let tree = self.collection();
        for key in self.get_value() {
            if tree.has(&key) && self.selectable(&key) {
                data.append(name.clone(), key);
            }
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        if !self.disabled() {
            let selected = self.get_value();
            let visible = self.roving();
            let selected = selected.iter().find(|key| visible.contains(key));
            TreeApi::focus(self, selected.map(AsRef::as_ref), window, cx);
        }
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.context
            .element("root", None)
            .is_some_and(|root| root.focus().contains_focused(window, cx))
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.context.element("root", None)?.bounds()
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        let options = self.context.options();
        self.range.take();
        self.pending_focus.take();
        self.deep_open.borrow_mut().clear();
        self.expand_all.take();
        self.cancel_reorder();
        self.loads.borrow_mut().clear();
        self.typeahead.borrow_mut().reset();
        self.value.request(
            options.default_value.clone(),
            change(
                TreeValueChangeReason::Imperative,
                ChangeSource::Programmatic,
            ),
            |value, details| {
                if let Some(callback) = &options.on_value_change {
                    callback(value, details, window, cx);
                }
            },
        );
        self.expanded.request(
            options.default_expanded.clone(),
            change(
                TreeExpandedChangeReason::Imperative,
                ChangeSource::Programmatic,
            ),
            |value, details| {
                if let Some(callback) = &options.on_expanded_change {
                    callback(value, details, window, cx);
                }
            },
        );
        self.checked.request(
            options.default_checked.clone(),
            change(
                TreeCheckedChangeReason::Imperative,
                ChangeSource::Programmatic,
            ),
            |value, details| {
                if let Some(callback) = &options.on_checked_change {
                    callback(value, details, window, cx);
                }
            },
        );
        self.context.notify(cx);
    }
}

fn change<R>(reason: R, source: ChangeSource) -> How<R> {
    EventDetails {
        reason,
        source,
        event: None,
    }
}

impl TreeApi {
    fn choices(&self) -> Vec<(SharedString, SharedString)> {
        let options = self.context.options();
        let data = Self::data(&options);
        if !data.is_empty() {
            return tree_data_nodes(&data)
                .into_iter()
                .map(|(node, item)| (node.key, item.label.clone()))
                .collect();
        }
        let labels = self.labels.borrow();
        self.collection()
            .keys()
            .into_iter()
            .map(|key| {
                let label = self
                    .context
                    .props::<TreeItemProps>("item", &key)
                    .and_then(|item| item.label.clone())
                    .or_else(|| labels.get(&key).cloned())
                    .unwrap_or_else(|| key.clone());
                (key, label)
            })
            .collect()
    }

    fn resolve_key(&self, value: &Json) -> Result<SharedString, String> {
        let text = value.as_str().ok_or("Expected a tree key or label")?;
        let key = SharedString::from(text.to_owned());
        if self.collection().has(&key) {
            return if self.selectable(&key) {
                Ok(key)
            } else {
                Err("Tree node is unavailable".into())
            };
        }
        let folded = crate::fold(text);
        let mut matches = self
            .choices()
            .into_iter()
            .filter(|(key, label)| self.selectable(key) && crate::fold(label) == folded);
        match (matches.next(), matches.next()) {
            (Some((key, _)), None) => Ok(key),
            _ => Err("Expected an enabled tree node with a unique key or label".into()),
        }
    }

    fn resolve_keys(&self, value: &Json, held: &[SharedString]) -> Result<TreeValue, String> {
        if value.is_null() {
            return Ok(Vec::new());
        }
        let values = value
            .as_array()
            .map_or(std::slice::from_ref(value), Vec::as_slice);
        let mut keys = Vec::new();
        for value in values {
            let key = match value.as_str().and_then(|text| {
                held.iter()
                    .find(|key| key.as_ref() == text && !self.collection().has(key))
            }) {
                Some(key) => key.clone(),
                None => self.resolve_key(value)?,
            };
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        Ok(keys)
    }
}

/// Connects a mounted Tree controller to the native agent registry.
#[derive(Clone, Debug)]
pub struct TreeAgentBinding {
    label: SharedString,
    controller: TreeController,
}

impl TreeAgentBinding {
    /// Creates the binding for the controller passed to the Tree root.
    #[must_use]
    pub fn new(label: impl Into<SharedString>, controller: TreeController) -> Self {
        Self {
            label: label.into(),
            controller,
        }
    }

    fn run(
        api: &TreeApi,
        action: &str,
        args: &[Json],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let options = api.context.options();
        if options.disabled
            || (options.read_only && !matches!(action, "expand" | "collapse" | "setExpanded"))
        {
            return Err("Tree is unavailable for this action".into());
        }
        let source = ChangeSource::Agent;
        let accepted = match (action, args) {
            ("setValue", [value]) if options.mode != TreeMode::None => {
                let keys = api.resolve_keys(value, &api.get_value())?;
                if options.mode == TreeMode::Single && keys.len() > 1 {
                    return Err("Only one tree node can be selected".into());
                }
                if api.get_value() == keys {
                    return Ok(());
                }
                api.range.take();
                api.set_value(
                    keys,
                    change(TreeValueChangeReason::Imperative, source),
                    window,
                    cx,
                )
            }
            ("setChecked", [value]) if options.checkable => {
                let keys = api.resolve_keys(value, &api.get_checked())?;
                if api.get_checked() == keys {
                    return Ok(());
                }
                api.set_checked(
                    keys,
                    change(TreeCheckedChangeReason::Imperative, source),
                    window,
                    cx,
                )
            }
            ("setExpanded", [value]) => {
                let keys = api.resolve_keys(value, &api.get_expanded())?;
                if keys
                    .iter()
                    .any(|key| api.collection().has(key) && !api.collection().is_branch(key))
                {
                    return Err("Expected tree branches".into());
                }
                if api.get_expanded() == keys {
                    return Ok(());
                }
                api.set_expanded(
                    keys,
                    change(TreeExpandedChangeReason::Imperative, source),
                    window,
                    cx,
                )
            }
            ("expand" | "collapse", [value]) => {
                let key = api.resolve_key(value)?;
                if !api.collection().is_branch(&key) {
                    return Err("Expected a tree branch".into());
                }
                let open = action == "expand";
                if api.is_expanded(&key) == open
                    && !matches!(
                        api.loads.borrow().get(&key),
                        Some(ChildLoad::Loading { .. })
                    )
                {
                    return Ok(());
                }
                api.set_branch(
                    key,
                    open,
                    change(TreeExpandedChangeReason::Imperative, source),
                    window,
                    cx,
                )
            }
            ("press", [value]) => {
                let key = api.resolve_key(value)?;
                if !api.roving().contains(&key) {
                    return Err("Tree node is hidden".into());
                }
                let props = api
                    .context
                    .props::<TreeItemProps>("item", &key)
                    .unwrap_or_else(|| {
                        Rc::new(TreeItemProps {
                            branch: api.collection().is_branch(&key),
                            value: key,
                            ..Default::default()
                        })
                    });
                api.activate(
                    &props,
                    Press {
                        event: None,
                        source,
                    },
                    window,
                    cx,
                );
                true
            }
            _ => return Err("Invalid tree action".into()),
        };
        if accepted {
            Ok(())
        } else {
            Err("Tree change was canceled".into())
        }
    }
}

impl AgentControl for TreeAgentBinding {
    fn name(&self) -> (&str, &str) {
        ("tree", &self.label)
    }

    fn inspect(&self) -> State {
        let Some(api) = self.controller.0.instance() else {
            return State::default();
        };
        let options = api.context.options();
        let value = api.get_value();
        let multiple = options.mode == TreeMode::Multiple;
        let mut state = State::writable(if multiple {
            json!(value)
        } else {
            json!(value.first())
        });
        state.actions.clear();
        let choices = api.choices();
        let disabled: Vec<_> = choices
            .iter()
            .filter_map(|(key, _)| (!api.selectable(key)).then_some(key))
            .collect();
        state
            .properties
            .insert("disabledItems".into(), json!(disabled));
        state.items = choices.iter().map(|(_, label)| label.to_string()).collect();
        state.choice_labels = Some(
            choices
                .into_iter()
                .map(|(key, label)| (json!(key), label.to_string()))
                .collect(),
        );
        state.properties.insert("multiple".into(), multiple.into());
        state
            .properties
            .insert("disabled".into(), options.disabled.into());
        state
            .properties
            .insert("readOnly".into(), options.read_only.into());
        state
            .properties
            .insert("expanded".into(), json!(api.get_expanded()));
        if options.checkable {
            state
                .properties
                .insert("checked".into(), json!(api.get_checked()));
        }
        if !options.disabled {
            state.actions.extend(["expand", "collapse", "setExpanded"]);
            if !options.read_only {
                state.actions.push("press");
                if options.mode != TreeMode::None {
                    state.actions.push("setValue");
                }
                if options.checkable {
                    state.actions.push("setChecked");
                }
            }
        }
        state
    }

    fn resolve_choice(&self, value: &Json) -> Result<Json, String> {
        let api = self.controller.0.instance().ok_or("Tree is unmounted")?;
        Ok(json!(api.resolve_key(value)?))
    }

    fn apply(&mut self, action: &str, args: &[Json], cx: &mut Context<Self>) -> Result<(), String> {
        let api = self.controller.0.instance().ok_or("Tree is unmounted")?;
        let window = api.window.get().ok_or("Tree's window is closed")?;
        window
            .update(cx, |_, window, cx| {
                Self::run(&api, action, args, window, cx)
            })
            .map_err(|error| error.to_string())??;
        cx.notify();
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Json],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        let api = self.controller.0.instance().ok_or("Tree is unmounted")?;
        Self::run(&api, action, args, window, cx)?;
        cx.notify();
        Ok(None)
    }
}
