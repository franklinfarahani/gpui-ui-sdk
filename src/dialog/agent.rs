use super::*;
use crate::{
    agent::{Control, State},
    drawer::{Drawer, SnapPoint},
};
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
    session: Cell<Option<u64>>,
    pub(super) buttons: RefCell<Vec<(SharedString, FocusHandle, DialogCloseProps<R>)>>,
    pub(super) title: RefCell<Option<SharedString>>,
    pub(super) description: RefCell<Option<SharedString>>,
}
impl<P, R> Default for Bindings<P, R> {
    fn default() -> Self {
        Self {
            triggers: RefCell::default(),
            session: Cell::default(),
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
    pub(super) fn clear(
        &self,
        session: u64,
        title: Option<SharedString>,
        description: Option<SharedString>,
    ) {
        self.session.set(Some(session));
        self.buttons.borrow_mut().clear();
        self.title.replace(title);
        self.description.replace(description);
    }
}

impl<const A: bool> AsRef<DialogRoot<SharedString, String, A>>
    for DialogRoot<SharedString, String, A>
{
    fn as_ref(&self) -> &Self {
        self
    }
}

impl AsRef<Dialog<SharedString, String>> for Drawer<SharedString, String> {
    fn as_ref(&self) -> &Dialog<SharedString, String> {
        self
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
        let triggers = bindings.triggers.borrow();
        let enabled = triggers
            .iter()
            .filter(|t| t.lease.upgrade().is_some() && !t.disabled);
        let labels = if open && bindings.session.get() == Some(self.local.session.get()) {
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
                .filter_map(|(_, _, props)| props.label.as_ref().map(ToString::to_string))
                .collect::<Vec<_>>()
        } else if open {
            Vec::new()
        } else {
            enabled
                .clone()
                .map(|trigger| trigger.label.to_string())
                .collect()
        };
        if self.label.is_empty()
            && let Some(trigger) = enabled.clone().next()
        {
            state
                .properties
                .entry("_agentLabel".to_owned())
                .or_insert_with(|| json!(trigger.label.as_str()));
        }
        state.value = json!(open);
        state.properties.insert("open".into(), json!(open));
        state.properties.insert("buttons".into(), json!(labels));
        state.items = labels;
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
        self.apply_popup_in(action, args, window, cx)
    }
}

impl Control for Drawer<SharedString, String> {
    fn name(&self) -> (&str, &str) {
        ("drawer", self.as_ref().name().1)
    }

    fn dialog_layer(&self) -> Option<(u32, bool)> {
        self.as_ref().dialog_layer()
    }

    fn inspect(&self) -> State {
        let mut state = self.as_ref().inspect();
        let point = match self.api().get_snap_point() {
            None => Value::Null,
            Some(SnapPoint::Number(value)) => json!(value),
            Some(point) => json!(point.to_string()),
        };
        state.properties.insert("snapPoint".into(), point);
        if !state.actions.is_empty() {
            state.actions.extend(["setOpen", "setSnapPoint", "close"]);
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
        match (action, args) {
            ("setSnapPoint", [value]) => {
                let point = parse_snap_point(value).ok_or("Expected a snap point")?;
                let api = self.api();
                if api.get_snap_point() != Some(point)
                    && !api.set_snap_point(point, None, window, cx)
                {
                    return Err("Snap point change was refused".into());
                }
                cx.notify();
                Ok(None)
            }
            ("setOpen", [Value::Bool(true)]) => {
                self.as_ref().apply_popup_in("open", &[], window, cx)
            }
            ("setOpen", [Value::Bool(false)]) | ("close", []) => {
                let api = self.api();
                if api.is_open() && !api.set_open(false, Default::default(), window, cx) {
                    return Err("Popup closing was refused".into());
                }
                if api.is_open() {
                    return Err("Popup is still open".into());
                }
                cx.notify();
                Ok(None)
            }
            _ => self.as_ref().apply_popup_in(action, args, window, cx),
        }
    }
}

fn parse_snap_point(value: &Value) -> Option<SnapPoint> {
    if let Some(number) = value.as_f64() {
        return Some(SnapPoint::Number(number));
    }
    let text = value.as_str()?.trim();
    if text == "content" {
        return Some(SnapPoint::Content);
    }
    for (suffix, kind) in [
        ("px", SnapPoint::Px as fn(f64) -> SnapPoint),
        ("rem", SnapPoint::Rem),
        ("%", SnapPoint::Percent),
        ("", SnapPoint::Number),
    ] {
        if let Some(number) = text.strip_suffix(suffix)
            && let Ok(number) = number.parse::<f64>()
            && number.is_finite()
        {
            return Some(kind(number));
        }
    }
    None
}

impl<const A: bool> DialogRoot<SharedString, String, A> {
    fn apply_popup_in<T: AsRef<Self> + 'static>(
        &self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        let mut payload = None;
        let mut via = None;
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
            ("press" | "click", [Value::String(label)]) => Some(label.clone()),
            ("press", [Value::String(label), Value::String(trigger)]) if !self.api.is_open() => {
                via = Some(trigger.clone());
                Some(label.clone())
            }
            _ => return Err("Expected open or press with the name of a button".into()),
        };
        if self.api.is_open() {
            return match requested {
                Some(label) => self.press_named(&label, false, window, cx),
                None if action == "open" => {
                    if payload.is_some() {
                        self.api.open_for_agent(payload, None, window, cx)?;
                        cx.notify();
                    }
                    Ok(None)
                }
                None => Err("Name the button to press".into()),
            };
        }

        let mut trigger_id = None;
        let mut button = requested;
        if action != "open" {
            let triggers = self.bindings.triggers.borrow();
            let live = triggers.iter().filter(|t| t.lease.upgrade().is_some());
            let selected = if let Some(name) = via.as_ref().or(button.as_ref()) {
                crate::agent::named_button(live.clone().map(|t| (t.label.as_str(), t)), name)?
            } else {
                let mut enabled = live.clone().filter(|t| !t.disabled);
                let first = enabled.next().ok_or("No enabled trigger")?;
                if enabled.next().is_some() {
                    return Err("Name the trigger to press".into());
                }
                Some(first)
            };
            if via.is_some() && selected.is_none() {
                return Err("The trigger was removed".into());
            }
            if let Some(trigger) = selected {
                if via.is_none() {
                    button = None;
                }
                if trigger.disabled {
                    return Err("The trigger is disabled".into());
                }
                payload.clone_from(&trigger.payload);
                trigger_id = Some(trigger.id.clone());
            } else if live.clone().next().is_some() && live.clone().all(|t| t.disabled) {
                return Err("The trigger is disabled".into());
            }
        }
        self.api
            .open_for_agent(payload.clone(), trigger_id, window, cx)?;
        cx.notify();
        // The content and its app-owned buttons are bound during render. Let
        // this opening draw before dispatching this or the next agent step.
        let session = self.local.session.get();
        let cause = Cause::current();
        Ok(Some(cx.spawn_in(window, async move |root, cx| {
            cx.update(|window, cx| window.draw(cx).clear(cx))
                .map_err(|_| "Dialog window was removed")?;
            let Some(label) = button else {
                return Ok(());
            };
            let pending = cx
                .update(|window, cx| {
                    let root = root.upgrade().ok_or("Dialog was removed")?;
                    root.update(cx, |root, cx| {
                        let root = root.as_ref();
                        cause.run(|| {
                            if !root.api.is_open()
                                || root.local.session.get() != session
                                || root.api.get_payload() != payload
                            {
                                return Err("Dialog was replaced".to_owned());
                            }
                            if crate::platform::blocking_dialog(window, cx)
                                > root.nesting.order.get()
                            {
                                return Err("Dialog is no longer in the foreground".into());
                            }
                            root.press_named(&label, true, window, cx)
                        })
                    })
                })
                .map_err(|_| "Dialog window was removed")?;
            match pending {
                Ok(Some(action)) => action.await,
                Ok(None) => Ok(()),
                Err(error) => {
                    // A lookup failure closes only the opening made by this
                    // press. Wait for its retained surface to leave the stack.
                    for _ in 0..60 {
                        let exiting = cx
                            .update(|_, cx| {
                                root.upgrade().is_some_and(|entity| {
                                    let root = entity.read(cx).as_ref();
                                    let state = root.api.state();
                                    root.local.session.get() == session.wrapping_add(1)
                                        && !state.open
                                        && state.mounted
                                })
                            })
                            .unwrap_or(false);
                        if !exiting {
                            break;
                        }
                        cx.background_executor()
                            .timer(Duration::from_millis(16))
                            .await;
                    }
                    Err(error)
                }
            }
        })))
    }

    fn press_named<T: 'static>(
        &self,
        label: &str,
        temporary: bool,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        let find = || {
            if self.bindings.session.get() != Some(self.local.session.get()) {
                return Err("Dialog content has changed".into());
            }
            let buttons = self.bindings.buttons.borrow();
            let rendered = buttons
                .iter()
                .filter(|(_, focus, _)| focus.is_rendered(window))
                .filter_map(|(id, _, props)| Some((props.label.as_deref()?, (id, props))));
            crate::agent::named_button(rendered, label)?
                .map(|(id, props)| (id.clone(), props.clone()))
                .ok_or_else(|| format!("No button \"{label}\"."))
        };
        let (id, props) = find().inspect_err(|_| {
            if temporary {
                self.api.close(Default::default(), None, window, cx);
            }
        })?;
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

        Ok(None)
    }
}
