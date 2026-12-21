use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    App, AsyncWindowContext, Context, ElementId, Entity, SharedString, Task, WeakEntity, Window,
};
use serde_json::{Value, json};

use crate::{
    agent::{Control, State},
    kernel::Cause,
};

use super::{LayerId, OpenReason, OverlayHost, Popup};

type Enabled = Rc<dyn Fn(&Popup, &App) -> bool>;
type Confirmation = Rc<dyn Fn(&str, &mut Window, &mut App) -> Task<bool>>;
type Activate =
    Rc<dyn Fn(&mut Popup, &mut Window, &mut Context<Popup>) -> Task<Result<(), String>>>;
type Factory = Box<dyn Fn() -> Option<Popup>>;

/// An opt-in button whose public label and native activation are available to the agent.
#[derive(Clone)]
pub struct PopupAgentButton {
    label: SharedString,
    enabled: Option<Enabled>,
    confirmation: Option<(SharedString, Option<Confirmation>)>,
    activate: Activate,
}

impl std::fmt::Debug for PopupAgentButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopupAgentButton")
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl PopupAgentButton {
    /// Use the same activation handler as the native button. Return public error messages.
    pub fn new(
        label: impl Into<SharedString>,
        activate: impl Fn(&mut Popup, &mut Window, &mut Context<Popup>) -> Task<Result<(), String>>
        + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            enabled: None,
            confirmation: None,
            activate: Rc::new(activate),
        }
    }

    /// Check the native button's effective availability, including ancestor restrictions.
    #[must_use]
    pub fn enabled_when(mut self, enabled: impl Fn(&Popup, &App) -> bool + 'static) -> Self {
        self.enabled = Some(Rc::new(enabled));
        self
    }

    /// Require confirmation. Without an approval callback, the activation is refused.
    #[must_use]
    pub fn confirm(mut self, prompt: impl Into<SharedString>) -> Self {
        self.confirmation = Some((prompt.into(), None));
        self
    }

    /// Ask the owner for approval after the button becomes available.
    #[must_use]
    pub fn confirm_with(
        mut self,
        prompt: impl Into<SharedString>,
        ask: impl Fn(&str, &mut Window, &mut App) -> Task<bool> + 'static,
    ) -> Self {
        self.confirmation = Some((prompt.into(), Some(Rc::new(ask))));
        self
    }

    fn check_enabled(&self, popup: &Popup, cx: &App) -> Result<(), String> {
        if self
            .enabled
            .as_ref()
            .is_some_and(|enabled| !enabled(popup, cx))
        {
            return Err(format!("\"{}\" is disabled now.", self.label));
        }
        Ok(())
    }
}

#[derive(Debug)]
struct OpenPopup {
    id: LayerId,
    title: String,
    text: Vec<String>,
    labels: Vec<String>,
}

#[derive(Debug)]
struct RegisteredTrigger {
    order: usize,
    id: ElementId,
    label: SharedString,
    payload: Option<SharedString>,
}

#[derive(Debug, Clone)]
pub(super) struct PopupBinding {
    host: WeakEntity<OverlayHost>,
    open: Rc<RefCell<Vec<OpenPopup>>>,
    text: Vec<String>,
}

#[derive(Debug)]
pub(super) struct PopupRegistration {
    binding: PopupBinding,
    id: LayerId,
}

impl Drop for PopupRegistration {
    fn drop(&mut self) {
        self.binding
            .open
            .borrow_mut()
            .retain(|open| open.id != self.id);
    }
}

impl Popup {
    /// Expose an explicitly registered public button while this popup is mounted.
    #[must_use]
    pub fn agent_button(mut self, button: PopupAgentButton) -> Self {
        self.agent_buttons.push(button);
        self
    }

    pub(super) fn register_agent_mount(
        &self,
        id: LayerId,
        cx: &Context<OverlayHost>,
    ) -> Option<PopupRegistration> {
        let binding = self.agent_binding.as_ref()?.clone();
        if binding.host != cx.weak_entity() {
            return None;
        }
        let labels = self
            .agent_buttons
            .iter()
            .map(|button| button.label.to_string())
            .collect();
        binding.open.borrow_mut().push(OpenPopup {
            id,
            title: self.title.to_string(),
            text: binding.text.clone(),
            labels,
        });
        Some(PopupRegistration { binding, id })
    }
}

/// A persistent agent control for a popup that may be closed when the agent queries it.
/// Register it with `Agent::track` and supply only a public label and public buttons.
pub struct PopupControl {
    label: SharedString,
    binding: PopupBinding,
    factory: Factory,
    trigger: Option<ElementId>,
    triggers: Vec<RegisteredTrigger>,
}

impl std::fmt::Debug for PopupControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopupControl")
            .field("label", &self.label)
            .field("binding", &self.binding)
            .field("trigger", &self.trigger)
            .finish_non_exhaustive()
    }
}

impl PopupControl {
    /// Create a control for one popup in the given host. The factory runs only on activation.
    pub fn new(
        label: impl Into<SharedString>,
        host: &Entity<OverlayHost>,
        factory: impl Fn() -> Option<Popup> + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            binding: PopupBinding {
                host: host.downgrade(),
                open: Rc::default(),
                text: Vec::new(),
            },
            factory: Box::new(factory),
            trigger: None,
            triggers: Vec::new(),
        }
    }

    /// Associate agent openings with the native trigger's element ID.
    #[must_use]
    pub fn trigger(mut self, id: impl Into<ElementId>) -> Self {
        self.trigger = Some(id.into());
        self
    }

    /// Registers a shared popup trigger in its visual order with its public name and payload.
    #[must_use]
    pub fn named_trigger(
        mut self,
        order: usize,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        payload: Option<SharedString>,
    ) -> Self {
        let id = id.into();
        self.triggers.retain(|trigger| trigger.id != id);
        self.triggers.push(RegisteredTrigger {
            order,
            id,
            label: label.into(),
            payload,
        });
        self.triggers.sort_by_key(|trigger| trigger.order);
        self
    }

    /// Exposes public popup text. Supply only text intended for the agent.
    #[must_use]
    pub fn public_text(mut self, text: impl IntoIterator<Item = SharedString>) -> Self {
        self.binding.text = text
            .into_iter()
            .take(10)
            .map(|line| {
                let mut chars = line.chars();
                let mut limited: String = chars.by_ref().take(1500).collect();
                if chars.next().is_some() {
                    limited.push('…');
                }
                limited
            })
            .collect();
        self
    }

    /// The currently mounted layer, for hosts that scope agent access to modal layers.
    #[must_use]
    pub fn layer(&self) -> Option<LayerId> {
        self.binding.open.borrow().last().map(|open| open.id)
    }

    /// Bind an owner-created popup to this control before mounting it on the same host.
    #[must_use]
    pub fn bind(&self, mut popup: Popup) -> Popup {
        popup.agent_binding = Some(self.binding.clone());
        popup
    }
}

fn folded(text: &str) -> String {
    crate::fold(&text.replace(['ß', 'ẞ'], "ss"))
}

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect()
}

fn button_match(buttons: &[PopupAgentButton], text: &str) -> Result<PopupAgentButton, String> {
    let needle = folded(text);
    let asked = words(&needle);
    let mut candidates = [Vec::new(), Vec::new(), Vec::new()];
    for button in buttons {
        let label = folded(&button.label);
        let parts = words(&label);
        if label == needle {
            candidates[0].push(button);
        } else if !asked.is_empty() && parts.windows(asked.len()).any(|part| part == asked) {
            candidates[1].push(button);
        } else if let [first, rest @ ..] = parts.as_slice()
            && !rest.is_empty()
            && asked.first() == Some(first)
        {
            let mut remaining = asked[1..].iter();
            if rest.iter().all(|word| remaining.any(|asked| asked == word)) {
                candidates[2].push(button);
            }
        }
    }
    match candidates
        .iter()
        .find(|matches| !matches.is_empty())
        .map(Vec::as_slice)
    {
        Some([button]) => Ok((*button).clone()),
        Some(matches) => Err(format!(
            "\"{text}\" names {} buttons. Use the whole text of one.",
            matches.len()
        )),
        None => Err(format!("No button \"{text}\".")),
    }
}

impl Control for PopupControl {
    fn current_layer(&self, host: &Entity<OverlayHost>) -> Option<LayerId> {
        if self.binding.host.upgrade()?.entity_id() != host.entity_id() {
            return None;
        }
        self.layer()
    }
    fn name(&self) -> (&str, &str) {
        ("popup", &self.label)
    }

    fn inspect(&self) -> State {
        let open = self.binding.open.borrow();
        let mut state = State::default();
        state
            .properties
            .insert("open".into(), json!(!open.is_empty()));
        if let Some(open) = open.last() {
            state.items.clone_from(&open.labels);
            state
                .properties
                .insert("buttons".into(), json!(open.labels));
            if !open.text.is_empty() {
                state.properties.insert("text".into(), json!(open.text));
            }
            if self.label.is_empty() && !open.title.is_empty() {
                state
                    .properties
                    .insert("_agentLabel".into(), json!(open.title));
            }
        } else if !self.triggers.is_empty() {
            let labels = self
                .triggers
                .iter()
                .map(|trigger| trigger.label.as_ref())
                .collect::<Vec<_>>();
            state.properties.insert("buttons".into(), json!(labels));
        }
        if !self.label.is_empty() || open.last().is_some_and(|open| !open.title.is_empty()) {
            state.actions = vec!["open", "press", "click"];
        } else {
            return State::default();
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
        let text = match (action, args) {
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
            ("press" | "click", [Value::String(text)]) => Some(text),
            _ => return Err("Expected press with the text of a button inside the popup".into()),
        };
        let host = self
            .binding
            .host
            .upgrade()
            .ok_or("Popup host was removed")?;
        let open = self.layer();
        let mut selected_trigger =
            if open.is_none() && matches!(action, "press" | "click") && text.is_none() {
                self.triggers.first()
            } else {
                None
            };
        if let Some(trigger) = selected_trigger {
            payload.clone_from(&trigger.payload);
        }
        let text = if open.is_none()
            && let Some(text) = text
            && !self.triggers.is_empty()
        {
            let needle = folded(text);
            let mut matching = self
                .triggers
                .iter()
                .filter(|trigger| folded(&trigger.label) == needle);
            if let Some(trigger) = matching.next() {
                if matching.next().is_some() {
                    return Err(format!("More than one trigger is named {text:?}."));
                }
                selected_trigger = Some(trigger);
                payload.clone_from(&trigger.payload);
                None
            } else {
                Some(text)
            }
        } else {
            text
        };
        let (id, opened) = if let Some(id) = open {
            (id, false)
        } else {
            let mut popup = self.bind((self.factory)().ok_or("Popup opening was refused")?);
            popup.open_reason = OpenReason::Agent;
            let trigger = selected_trigger
                .map(|trigger| trigger.id.clone())
                .or_else(|| self.trigger.clone());
            popup.active_trigger = trigger.clone();
            if let Some(payload) = payload {
                popup = popup.with_payload(payload);
            }
            let id = host
                .update(cx, |host, cx| {
                    let (id, _) = host.request_open(popup, window, cx)?;
                    host.entries
                        .iter_mut()
                        .find(|entry| entry.id == id)?
                        .press_trigger = trigger;
                    Some(id)
                })
                .ok_or("Popup opening was refused")?;
            (id, true)
        };

        let Some(text) = text else {
            return Ok(None);
        };
        let target = host
            .read(cx)
            .entry(id)
            .ok_or("Popup was closed")?
            .popup
            .clone();
        let popup = target.read(cx);
        let trigger = popup.active_trigger.clone();
        let payload = popup.payload.clone();
        let button = button_match(&popup.agent_buttons, text).and_then(|button| {
            button.check_enabled(popup, cx)?;
            Ok(button)
        });
        let button = match button {
            Ok(button) => button,
            Err(error) if opened => {
                host.update(cx, |host, cx| host.close(id, None, window, cx));
                if !host.read(cx).exiting.iter().any(|exit| exit.id == id) {
                    return Err(error);
                }
                let host = host.downgrade();
                return Ok(Some(cx.spawn_in(window, async move |_, cx| {
                    wait_for_exit(&host, id, cx).await;
                    Err(error)
                })));
            }
            Err(error) => return Err(error),
        };
        let cause = Cause::current();
        let approval = button
            .confirmation
            .as_ref()
            .and_then(|(prompt, ask)| ask.as_ref().map(|ask| ask(prompt, window, cx)));
        let host = host.downgrade();
        Ok(Some(cx.spawn_in(window, async move |_, cx| {
            let result = async {
                if let Some((prompt, _)) = &button.confirmation {
                    let approval = approval.ok_or("Needs a person")?;
                    if !approval.await {
                        return Err(format!("The person said no to \"{prompt}\"."));
                    }
                }
                let pending = cx
                    .update(|window, cx| {
                        let host = host.upgrade().ok_or("Popup host was removed")?;
                        let overlay = host.read(cx);
                        if !overlay.permits_interaction(Some(id), cx) {
                            return Err("Popup is no longer in the foreground".to_owned());
                        }
                        let entry = overlay.entry(id).ok_or("Popup was closed")?;
                        let target = entry.popup.clone();
                        target.update(cx, |popup, cx| {
                            if popup.active_trigger != trigger || popup.payload != payload {
                                return Err("Popup target changed before activation".to_owned());
                            }
                            button.check_enabled(popup, cx)?;
                            Ok::<_, String>(cause.run(|| (button.activate)(popup, window, cx)))
                        })
                    })
                    .map_err(|_| "Popup window was removed".to_owned())??;
                pending.await
            }
            .await;
            if opened && result.is_err() {
                let _ = cx.update(|window, cx| {
                    cause.run(|| {
                        let _ = host.update(cx, |host, cx| {
                            if host.entry(id).is_some_and(|entry| {
                                let popup = entry.popup.read(cx);
                                popup.active_trigger == trigger && popup.payload == payload
                            }) {
                                host.close(id, None, window, cx);
                            }
                        });
                    })
                });
                wait_for_exit(&host, id, cx).await;
            }
            result
        })))
    }
}

async fn wait_for_exit(host: &WeakEntity<OverlayHost>, id: LayerId, cx: &mut AsyncWindowContext) {
    while cx
        .update(|_, cx| {
            host.upgrade()
                .is_some_and(|host| host.read(cx).exiting.iter().any(|exit| exit.id == id))
        })
        .unwrap_or(false)
    {
        cx.background_executor()
            .timer(Duration::from_millis(16))
            .await;
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "overlays")))]
mod tests;
