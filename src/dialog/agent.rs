use super::*;
use crate::agent::{Control, State};
use gpui::{Context, Task};
use serde_json::{Value, json};

struct Trigger<P> {
    id: SharedString,
    label: SharedString,
    payload: Option<P>,
    disabled: bool,
    lease: gpui::WeakEntity<()>,
}

// Only explicitly named controls are discoverable. The lease tracks removal
// even when the root survives a trigger in another view.
pub(super) struct Bindings<P, R> {
    triggers: RefCell<Vec<Trigger<P>>>,
    pub(super) buttons: RefCell<Vec<(SharedString, DialogCloseProps<R>)>>,
    pub(super) title: RefCell<Option<SharedString>>,
    pub(super) description: RefCell<Option<SharedString>>,
}
impl<P, R> Default for Bindings<P, R> {
    fn default() -> Self {
        Self {
            triggers: RefCell::default(),
            buttons: RefCell::default(),
            title: RefCell::default(),
            description: RefCell::default(),
        }
    }
}
impl<P: Clone, R> Bindings<P, R> {
    pub(super) fn trigger(
        &self,
        owner: usize,
        id: &SharedString,
        props: &DialogTriggerProps<P>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut triggers = self.triggers.borrow_mut();
        triggers.retain(|trigger| trigger.id != *id && trigger.lease.upgrade().is_some());
        if let Some(label) = props.label.clone() {
            let lease = window
                .use_keyed_state(
                    SharedString::from(format!("dialog-registration-{owner}-{id}")),
                    cx,
                    |_, _| (),
                )
                .downgrade();
            triggers.push(Trigger {
                id: id.clone(),
                label,
                payload: props.payload.clone(),
                disabled: props.disabled,
                lease,
            });
        }
    }
    pub(super) fn clear(&self, title: Option<SharedString>, description: Option<SharedString>) {
        self.buttons.borrow_mut().clear();
        self.title.replace(title);
        self.description.replace(description);
    }
}

impl<const A: bool> Control for DialogRoot<SharedString, String, A> {
    fn name(&self) -> (&str, &str) {
        ("dialog", &self.label)
    }
    fn dialog_layer(&self) -> Option<(u32, bool)> {
        let state = self.api.state();
        if !state.open {
            return None;
        }
        Some((self.nesting.order.get()?, state.modal == Modal::Full))
    }
    fn inspect(&self) -> State {
        let open = self.api.is_open();
        let mut state = State::default();
        let bindings = &self.bindings;
        let labels = if open {
            if let Some(text) = bindings.description.borrow().as_ref() {
                let mut line: String = text.chars().take(1500).collect();
                if line.len() < text.len() {
                    line.push('…');
                }
                state.properties.insert("text".into(), json!([line]));
            }
            if let Some(title) = bindings.title.borrow().as_ref() {
                state
                    .properties
                    .insert("title".into(), json!(title.as_str()));
                if self.label.is_empty() {
                    state
                        .properties
                        .insert("_agentLabel".into(), json!(title.as_str()));
                }
            }
            bindings
                .buttons
                .borrow()
                .iter()
                .filter_map(|(_, props)| props.label.as_ref().map(ToString::to_string))
                .collect::<Vec<_>>()
        } else {
            bindings
                .triggers
                .borrow()
                .iter()
                .filter(|trigger| trigger.lease.upgrade().is_some() && !trigger.disabled)
                .map(|trigger| trigger.label.to_string())
                .collect()
        };
        state.properties.insert("open".into(), json!(open));
        state.properties.insert("buttons".into(), json!(labels));
        if open {
            state.items = labels;
        }
        if !self.label.is_empty() || state.properties.contains_key("_agentLabel") {
            state.actions = vec!["open", "press", "click"];
        }
        state
    }
    fn apply(&mut self, _: &str, _: &[Value], _: &mut Context<Self>) -> Result<(), String> {
        Err("Popup activation requires a window".into())
    }
    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        let mut payload = None;
        let requested = match (action, args) {
            ("open", []) => None,
            ("open", [Value::Object(options)])
                if options.len() == 1 && options.contains_key("payload") =>
            {
                let value = &options["payload"];
                payload = Some(SharedString::from(
                    value
                        .as_str()
                        .map_or_else(|| value.to_string(), String::from),
                ));
                None
            }
            ("press" | "click", []) => None,
            ("press" | "click", [Value::String(label)]) => Some(crate::fold(label)),
            _ => return Err("Expected open or press with the name of a button".into()),
        };
        if self.api.is_open()
            && let Some(label) = requested
        {
            let (id, props) = {
                let buttons = self.bindings.buttons.borrow();
                let mut matches = buttons.iter().filter(|(_, props)| {
                    props
                        .label
                        .as_ref()
                        .is_some_and(|text| crate::fold(text) == label)
                });
                let target = matches
                    .next()
                    .ok_or_else(|| format!("No button \"{label}\"."))?
                    .clone();
                if matches.next().is_some() {
                    return Err(format!("More than one button is named {label:?}."));
                }
                target
            };
            if self.local.pending.borrow().is_some() {
                return Err("An action is pending".into());
            }
            DialogClose::press(self, &id, &props, window, cx);
            if self.local.pending.borrow().is_some() {
                let (send, receive) = futures_channel::oneshot::channel();
                self.local.wait.borrow_mut().push(send);
                return Ok(Some(cx.spawn(async move |_, _| {
                    receive
                        .await
                        .unwrap_or_else(|_| Err("Dialog removed".to_owned()))
                })));
            }
            if self.api.is_open() {
                return Err("Popup closing was refused".into());
            }
        } else {
            let mut reason = ChangeReason::Imperative;
            if action != "open" {
                let triggers = self.bindings.triggers.borrow();
                let mut matches = triggers.iter().filter(|t| {
                    t.lease.upgrade().is_some()
                        && requested
                            .as_ref()
                            .is_none_or(|label| crate::fold(&t.label) == *label)
                });
                let trigger = matches.next().ok_or("No matching trigger")?;
                if requested.is_some() && matches.next().is_some() {
                    return Err("More than one trigger has that name".into());
                }
                if trigger.disabled {
                    return Err("The trigger is disabled".into());
                }
                payload.clone_from(&trigger.payload);
                self.api.activate_trigger(trigger.id.clone());
                reason = ChangeReason::TriggerPress;
            }
            drop(self.api.open(
                popups::PopupOpenOptions {
                    reason: Some(reason),
                    payload,
                    ..Default::default()
                },
                window,
                cx,
            ));
            if !self.api.is_open() {
                return Err("Popup opening was refused".into());
            }
        }
        cx.notify();
        Ok(None)
    }
}
