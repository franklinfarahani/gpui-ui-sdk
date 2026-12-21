//! Registration of mounted Select parts with a native page agent.
use super::*;
use crate::agent::{Control, State};
use gpui::{AnyWindowHandle, Context};
use serde_json::{Value as Json, json};

/// GPUI agents track entities. This binding borrows a root through its controller
/// and exposes item keys while retaining the original payload for writes.
pub struct SelectBinding {
    controller: Controller<SelectApi>,
    label: SharedString,
    window: AnyWindowHandle,
    payload: Option<ItemPayload>,
    text_values: bool,
    numeric_values: bool,
}
type ItemPayload = Box<dyn Fn(&Value) -> Option<Json>>;
impl std::fmt::Debug for SelectBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectBinding")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}
impl SelectBinding {
    /// Bind the same controller passed to the root.
    #[must_use]
    pub fn new<T: 'static, M: 'static>(
        label: impl Into<SharedString>,
        controller: &SelectController<T, M>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        controller.1.borrow_mut().push(cx.weak_entity());
        let ty = std::any::TypeId::of::<T>();
        use std::any::TypeId;
        Self {
            label: label.into(),
            controller: controller.0.clone(),
            window: window.window_handle(),
            payload: None,
            text_values: ty == TypeId::of::<SharedString>(),
            numeric_values: [
                TypeId::of::<i8>(),
                TypeId::of::<i16>(),
                TypeId::of::<i32>(),
                TypeId::of::<i64>(),
                TypeId::of::<isize>(),
                TypeId::of::<u8>(),
                TypeId::of::<u16>(),
                TypeId::of::<u32>(),
                TypeId::of::<u64>(),
                TypeId::of::<usize>(),
                TypeId::of::<f32>(),
                TypeId::of::<f64>(),
            ]
            .contains(&ty),
        }
    }
    /// Let the agent recognize an application value before asking for approval.
    /// Only the public item key is included in snapshots and confirmation requests.
    /// Numeric values whose text matches the key retain their JSON number type.
    #[must_use]
    pub fn with_item_value<T: 'static>(mut self, encode: impl Fn(&T) -> Json + 'static) -> Self {
        self.payload = Some(Box::new(move |v| v.get::<T>().map(&encode)));
        self
    }
    fn key(&self, value: &Value, key: &str) -> Json {
        if let Some(Json::Number(number)) = self.payload.as_ref().and_then(|encode| encode(value))
            && number.to_string() == key
        {
            return Json::Number(number);
        }
        if self.numeric_values
            && let Some(number) = numeric_key(key)
        {
            return Json::Number(number);
        }
        json!(key)
    }
    fn run(
        &self,
        action: &str,
        args: &[Json],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let api = self
            .controller
            .instance()
            .ok_or("The select is not mounted")?;
        if api.is_disabled() {
            return Err("Select is disabled".into());
        }
        let accepted = match (action, args) {
            ("setOpen", [Json::Bool(open)]) => {
                api.is_open() == *open || api.set_open(*open, Default::default(), window, cx)
            }
            ("setQuery", [Json::String(query)]) => {
                api.query().as_str() == query
                    || api.set_query(query.clone(), Default::default(), window, cx)
            }
            ("clear", []) if !api.is_locked() => {
                api.value().is_empty() || api.clear(Default::default(), window, cx)
            }
            ("setValue", [value]) if !api.is_locked() => {
                let values = match (api.options().multiple, value) {
                    (true, Json::Array(values)) => values.as_slice(),
                    (false, Json::Null) => &[],
                    (false, Json::String(_) | Json::Number(_)) => std::slice::from_ref(value),
                    _ => return Err("Expected a selection of item keys".into()),
                };
                let rows = api.agent_rows();
                let next = values
                    .iter()
                    .map(|v| {
                        let mut matches = rows
                            .iter()
                            .filter(|row| self.key(&row.value, &row.key) == *v);
                        let Some(row) = matches.next() else {
                            if let Some(label) = v.as_str() {
                                let folded = crate::fold(label);
                                if rows.iter().any(|row| {
                                    row.disabled
                                        && api
                                            .options()
                                            .list
                                            .label(&row.value, || Some(row.label.clone()))
                                            .is_some_and(|text| crate::fold(&text) == folded)
                                }) {
                                    return Err(format!("Item {label:?} is disabled"));
                                }
                            }
                            let names = rows
                                .iter()
                                .map(|row| {
                                    let label = api
                                        .options()
                                        .list
                                        .label(&row.value, || Some(row.label.clone()))
                                        .unwrap_or_default();
                                    format!("{label} ({})", row.key)
                                })
                                .collect::<Vec<_>>()
                                .join(", ");
                            return Err(format!("Unknown item {v}. Available items: {names}"));
                        };
                        if matches.next().is_some() {
                            return Err(format!("Ambiguous option key {v}"));
                        }
                        if row.disabled {
                            return Err(format!("Item {:?} is disabled", row.label));
                        }
                        Ok(row.value.clone())
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                api.value() == next || api.set_value(next, Default::default(), window, cx)
            }
            _ => return Err("Unsupported Select action or arguments".into()),
        };
        accepted
            .then_some(())
            .ok_or_else(|| "Select refused the change".into())
    }
}
impl SelectApi {
    fn agent_rows(&self) -> Vec<crate::lists::Row> {
        self.options()
            .items
            .as_ref()
            .map_or_else(
                || self.rows(),
                |data| crate::lists::flatten_data(data, |value| self.to_key(value)),
            )
            .into_iter()
            .filter(|row| !row.pinned)
            .collect()
    }
}
fn numeric_key(key: &str) -> Option<serde_json::Number> {
    key.parse::<serde_json::Number>()
        .ok()
        .filter(|number| number.to_string() == key)
}

impl Control for SelectBinding {
    fn name(&self) -> (&str, &str) {
        ("select", &self.label)
    }
    fn resolve_choice(&self, value: &Json) -> Result<Json, String> {
        if !value.is_object() {
            return Ok(value.clone());
        }
        let encode = self.payload.as_ref().ok_or("Unknown option value")?;
        let api = self
            .controller
            .instance()
            .ok_or("The select is not mounted")?;
        let mut matches = api
            .agent_rows()
            .into_iter()
            .filter(|row| encode(&row.value).as_ref() == Some(value));
        let row = matches.next().ok_or("Unknown option value")?;
        if matches.next().is_some() {
            return Err("Ambiguous option value".into());
        }
        Ok(self.key(&row.value, &row.key))
    }
    fn choice_marks(&self, _cx: &App) -> Vec<(Json, String)> {
        let Some(api) = self.controller.instance() else {
            return Vec::new();
        };
        let rows = api.agent_rows();
        rows.iter()
            .filter_map(|row| {
                let props = api.context.props::<SelectItemProps>("item", &row.key)?;
                let mark = props.agent_confirm.as_ref()?;
                Some((self.key(&row.value, &row.key), mark.to_string()))
            })
            .collect()
    }
    fn wants_choice_discovery(&self) -> bool {
        self.controller.instance().is_some_and(|api| {
            let opts = api.options();
            !api.is_open()
                && !api.is_locked()
                && opts.on_open_change.is_some()
                && if opts.items.is_some() {
                    api.agent_rows().iter().any(|row| {
                        api.context
                            .props::<SelectItemProps>("item", &row.key)
                            .is_none()
                    })
                } else {
                    api.rows().is_empty()
                }
        })
    }
    fn normalize_choice_discovery(&self, step: &crate::agent::Step) -> crate::agent::Step {
        let mut step = step.clone();
        if self.numeric_values
            && let [arg @ Json::String(_)] = step.args.as_mut_slice()
            && let Some(number) = arg.as_str().and_then(numeric_key)
        {
            *arg = Json::Number(number);
        }
        step
    }
    fn begin_choice_discovery(
        &self,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<crate::agent::ChoiceDiscovery, String> {
        let api = self
            .controller
            .instance()
            .ok_or("The select is not mounted")?;
        api.inspecting.set(true);
        api.set_open(true, Default::default(), window, cx);
        if !api.is_open() {
            api.inspecting.set(false);
            return Err("The list stayed closed".into());
        }
        let weak = Rc::downgrade(&api);
        Ok(crate::agent::ChoiceDiscovery::new(move |window, cx| {
            if let Some(api) = weak.upgrade() {
                api.finish_inspection(window, cx);
            }
        }))
    }
    fn inspect(&self) -> State {
        let Some(api) = self.controller.instance() else {
            return State::default();
        };
        let keys = api
            .value()
            .iter()
            .map(|value| self.key(value, &api.to_key(value)))
            .collect::<Vec<_>>();
        let mut state = State {
            value: if api.options().multiple {
                Json::Array(keys)
            } else {
                keys.into_iter().next().unwrap_or_default()
            },
            ..Default::default()
        };
        let rows = api.agent_rows();
        let choices = rows
            .iter()
            .map(|row| {
                (
                    self.key(&row.value, &row.key),
                    api.options()
                        .list
                        .label(&row.value, || Some(row.label.clone()))
                        .unwrap_or_default()
                        .to_string(),
                )
            })
            .collect::<Vec<_>>();
        state.items = choices.iter().map(|(_, label)| label.clone()).collect();
        state.choice_labels = Some(choices);
        state.properties.insert(
            "disabledItems".into(),
            json!(
                rows.iter()
                    .filter(|r| r.disabled)
                    .map(|r| self.key(&r.value, &r.key))
                    .collect::<Vec<_>>()
            ),
        );
        state
            .properties
            .insert("open".into(), json!(api.is_open() && !api.inspecting.get()));
        if !api.is_open()
            && rows.is_empty()
            && api.options().items.is_none()
            && api.options().on_open_change.is_some()
        {
            state
                .properties
                .insert("note".into(), json!("This list renders its options while open. act's setValue takes an item's label."));
        }
        state
            .properties
            .insert("query".into(), json!(api.query().as_str()));
        state
            .properties
            .insert("multiple".into(), json!(api.options().multiple));
        state
            .properties
            .insert("disabled".into(), json!(api.is_disabled()));
        state
            .properties
            .insert("readOnly".into(), json!(api.options().read_only));
        if !api.is_disabled() {
            state.actions.extend(["setOpen", "setQuery"]);
            if !api.is_locked() {
                state.actions.extend(["setValue", "clear"]);
            }
        }
        state
    }
    fn restore(&mut self, value: &Json, cx: &mut Context<Self>) -> Result<(), String> {
        let api = self
            .controller
            .instance()
            .ok_or("The select is not mounted")?;
        let values = match value {
            Json::Null => &[][..],
            Json::Array(values) => values.as_slice(),
            _ => std::slice::from_ref(value),
        };
        let rows = api.agent_rows();
        let mut next = Vec::new();
        for key in values {
            let value = if let Some(row) = rows.iter().find(|r| self.key(&r.value, &r.key) == *key)
            {
                if row.disabled {
                    return Err("Cannot restore a disabled option".into());
                }
                row.value.clone()
            } else if self.text_values
                && let Some(key) = key.as_str()
            {
                // A saved text key may precede an asynchronous page. A typed
                // payload, on the other hand, must come from its owner.
                Value::restored(SharedString::new(key))
            } else {
                return Err("The saved option is not available".into());
            };
            if !api.selected(&next, &value) {
                next.push(value);
            }
            if !api.options().multiple {
                break;
            }
        }
        if self.inspect().value == *value {
            return Ok(());
        }
        let options = SelectChangeOptions {
            reason: Some(SelectValueChangeReason::Restore),
            event: None,
        };
        if !self
            .window
            .update(cx, |_, window, cx| api.set_value(next, options, window, cx))
            .map_err(|error| error.to_string())?
        {
            return Err("Select refused the restored value".into());
        }
        cx.notify();
        Ok(())
    }
    fn apply(&mut self, action: &str, args: &[Json], cx: &mut Context<Self>) -> Result<(), String> {
        self.window
            .update(cx, |_, window, cx| self.run(action, args, window, cx))
            .map_err(|e| e.to_string())??;
        cx.notify();
        Ok(())
    }
    fn apply_in(
        &mut self,
        action: &str,
        args: &[Json],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        self.run(action, args, window, cx)?;
        cx.notify();
        Ok(None)
    }
}
