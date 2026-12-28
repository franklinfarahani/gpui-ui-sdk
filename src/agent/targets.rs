use super::{Agent, AgentStep, Component, Entry, State, tools::words};
use gpui::{App, Context};
use serde_json::{Value, json};
use std::borrow::Cow;

pub(crate) fn folded_button(text: &str) -> String {
    crate::fold(&text.replace(['ß', 'ẞ'], "ss"))
}

fn button_words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect()
}

/// Rank labels like the upstream agent. Ambiguity at the best rank is a
/// refusal, even if the first match would be enabled.
pub(crate) fn named_button<S: AsRef<str>, T>(
    buttons: impl Iterator<Item = (S, T)>,
    text: &str,
) -> Result<Option<T>, String> {
    let needle = folded_button(text);
    let asked = button_words(&needle);
    let mut candidates = [Vec::new(), Vec::new(), Vec::new()];
    for (text, button) in buttons {
        let label = folded_button(text.as_ref());
        let parts = button_words(&label);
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
    for mut matches in candidates {
        match matches.len() {
            0 => continue,
            1 => return Ok(matches.pop()),
            count => {
                return Err(format!(
                    "\"{text}\" names {count} buttons. Use the whole text of one."
                ));
            }
        }
    }
    Ok(None)
}

fn button_matches(label: &str, requested: &str) -> bool {
    let term = words(requested);
    !term.is_empty() && format!(" {} ", words(label)).contains(&format!(" {term} "))
}

pub(super) enum ClosedHint {
    Missing,
    Ambiguous(Vec<u64>),
}

struct Candidate {
    key: u64,
    description: String,
    open_popup: bool,
    exact: bool,
    preference: u8,
}

impl Agent {
    /// Require the host to approve actions that select or remove a particular choice.
    /// Use the value returned by the query tool. Pass None to remove a mark.
    ///
    /// # Errors
    ///
    /// Returns an error when `target` names no control or more than one.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: a resolved key always has an entry.
    pub fn confirm_item(
        &mut self,
        target: &str,
        value: Value,
        prompt: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let key = self.resolve(target)?;
        let entry = self.entries.get_mut(&key).unwrap();
        entry.marks.retain(|(item, _)| *item != value);
        if let Some(message) = prompt {
            entry.marks.push((value, message));
        }
        cx.notify();
        Ok(())
    }

    fn matches_place(&self, mut key: u64, place: &str) -> bool {
        let mut sections = Vec::new();
        while let Some(entry) = self.entries.get(&key) {
            sections.push(entry.info.section.as_str());
            let Some((parent, _)) = &entry.parent else {
                break;
            };
            key = *parent;
            if let Some(owner) = self.entries.get(&key) {
                sections.extend([owner.info.label.as_str(), owner.info.component.as_str()]);
            }
        }
        let path = words(&sections.join(" "));
        !place.is_empty()
            && place
                .split_whitespace()
                .all(|part| path.split_whitespace().any(|word| word == part))
    }

    // Only disclose labels from registered public sections. In particular, an
    // unsuccessful lookup must never activate a panel or expose its values.
    pub(super) fn append_closed_hint(
        &self,
        message: &mut String,
        hint: ClosedHint,
        read: &super::tools::ClosedRead,
        cx: &App,
    ) {
        let allowed = |key| {
            let entry = self.entries.get(&key)?;
            if entry.parent.is_none() || entry.access.private() || !read.permits(self, key, cx) {
                return None;
            }
            let info = self.current(key, cx)?;
            (info.off_page && info.confirm.is_none() && !info.label.is_empty()).then_some(info)
        };
        if let ClosedHint::Ambiguous(keys) = hint {
            for info in keys.into_iter().filter_map(allowed) {
                message.push_str(&format!(" {} {} > {}.", info.id, info.section, info.label));
            }
            return;
        }
        let mut sections = std::collections::BTreeMap::<String, Vec<String>>::new();
        for info in self.entries.keys().copied().filter_map(allowed) {
            if info.section.is_empty() {
                continue;
            }
            let labels = sections.entry(info.section).or_default();
            if labels.len() < 3 && !labels.contains(&info.label) {
                labels.push(info.label);
            }
        }
        if !sections.is_empty() {
            message.push_str(" Behind what is closed:");
            for (name, labels) in sections.into_iter().take(10) {
                message.push_str(&format!(" {name}: {}.", labels.join(", ")));
            }
        }
    }

    fn append_modal_hint(&self, message: &mut String, cx: &App) {
        let Some(host) = self
            .overlay_host
            .as_ref()
            .and_then(gpui::WeakEntity::upgrade)
        else {
            return;
        };
        let Some(modal) = host.read(cx).modal_layer(cx) else {
            return;
        };
        let info = self.entries.iter().find_map(|(&key, entry)| {
            if entry.access.private() || entry.info.confirm.is_some() {
                return None;
            }
            let layer = entry
                .current_layer
                .as_ref()
                .and_then(|read| read(&host, cx))
                .or(entry.layer);
            if layer != Some(modal) || entry.info.component != "popup" {
                return None;
            }
            let info = self.current(key, cx)?;
            (!info.label.is_empty() && !info.off_page).then_some(info)
        });
        if let Some(info) = info {
            use std::fmt::Write as _;
            _ = write!(
                message,
                " {} ({}) is open over the rest of the page",
                info.label, info.id
            );
            if !info.state.items.is_empty() {
                _ = write!(
                    message,
                    ", with the buttons {}",
                    info.state.items.join(", ")
                );
            }
            message.push_str(": finish it or close it before a step on what it covers.");
        }
    }

    pub(super) fn resolve_step(
        &self,
        step: &AgentStep,
        hint: &mut Option<ClosedHint>,
        cx: &App,
    ) -> Result<u64, String> {
        let target = step.r#ref.trim();
        if target.starts_with('@') {
            return self.resolve(target);
        }
        let scope = target
            .rsplit_once('>')
            .map(|(place, name)| (words(place), name.trim()));
        let name = scope.as_ref().map_or(target, |(_, name)| *name);
        let term = words(name);
        let mut best = None;
        let mut matched = Vec::new();
        let text = crate::fold(name);
        for (&key, entry) in &self.entries {
            let Some(info) = self.current(key, cx) else {
                continue;
            };
            let has_term = |s: &str| {
                !term.is_empty() && format!(" {} ", words(s)).contains(&format!(" {term} "))
            };
            let literal = scope.is_some() && crate::fold(&info.label) == crate::fold(target);
            if !literal
                && let Some((place, _)) = &scope
                && !self.matches_place(key, place)
            {
                continue;
            }
            let label = has_term(&info.label)
                || info
                    .state
                    .properties
                    .get("row")
                    .and_then(Value::as_str)
                    .is_some_and(has_term)
                || crate::fold(&entry.info.label) == text;
            let tier = if literal {
                5
            } else if label {
                4
            } else if scope.is_none()
                && !info.label.is_empty()
                && term
                    .strip_suffix(&words(&info.label))
                    .and_then(|prefix| prefix.strip_suffix(' '))
                    .is_some_and(|place| self.matches_place(key, place))
            {
                3
            } else if info
                .state
                .items
                .iter()
                .any(|item| crate::fold(item) == text)
            {
                2
            } else if crate::fold(&info.component) == text
                || info.component.ends_with(&format!("-{text}"))
            {
                1
            } else {
                continue;
            };
            let action = info.action_alias(step);
            let actionable = action == "expect" || info.state.actions.contains(&action);
            let shared_trigger_proxy = action == "press"
                && step.args.is_empty()
                && info.is_popup()
                && info.state.properties.get("open").and_then(Value::as_bool) == Some(false)
                && info
                    .state
                    .properties
                    .get("buttons")
                    .and_then(Value::as_array)
                    .is_some_and(|buttons| {
                        buttons
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|label| crate::fold(label) == text)
                    });
            let rank = (!info.off_page, tier, actionable, !shared_trigger_proxy);
            if best.is_none_or(|score| rank > score) {
                best = Some(rank);
                matched.clear();
            }
            if best == Some(rank) {
                let (preference, open_popup) =
                    match (action, step.args.as_slice(), info.component.as_str()) {
                        ("press", [Value::String(name)], "button")
                            if button_matches(&info.label, name) =>
                        {
                            (2, false)
                        }
                        ("press", [Value::String(_)], _) if info.is_popup() => (
                            1,
                            info.state.properties.get("open").and_then(Value::as_bool)
                                == Some(true),
                        ),
                        _ => (0, false),
                    };
                matched.push(Candidate {
                    key,
                    description: if info.section.is_empty() {
                        format!("{} {}", info.id, info.label)
                    } else {
                        format!("{} {} > {}", info.id, info.section, info.label)
                    },
                    open_popup,
                    exact: crate::fold(&info.label) == text,
                    preference,
                });
            }
        }
        let Some(first) = matched.first() else {
            let mut message = format!("No component {target:?}.");
            *hint = Some(ClosedHint::Missing);
            self.append_modal_hint(&mut message, cx);
            return Err(message);
        };
        if matched.iter().all(|item| item.exact == first.exact) {
            let mut open = matched.iter().filter(|item| item.open_popup);
            if let Some(item) = open.next()
                && open.next().is_none()
            {
                return Ok(item.key);
            }
        }
        let preferred = matched.iter().map(|item| item.preference).max().unwrap();
        matched.retain(|item| item.preference == preferred);
        if let [item] = matched.as_slice() {
            return Ok(item.key);
        }
        if best.is_some_and(|(visible, ..)| !visible) {
            let count = matched.len();
            *hint = Some(ClosedHint::Ambiguous(
                matched.into_iter().map(|item| item.key).collect(),
            ));
            return Err(format!("{target:?} names {count} components. Use a ref."));
        }
        let descriptions = matched
            .into_iter()
            .map(|item| item.description)
            .collect::<Vec<_>>();
        Err(format!(
            "{target:?} names {} components ({}). Use a ref.",
            descriptions.len(),
            descriptions.join(", ")
        ))
    }
}

impl State {
    pub(super) fn enabled(&self, key: &Value) -> bool {
        !self
            .properties
            .get("disabledItems")
            .and_then(Value::as_array)
            .is_some_and(|items| items.contains(key))
    }

    pub(super) fn choice_key(&self, index: usize) -> Value {
        self.choice_labels
            .as_ref()
            .and_then(|labels| labels.get(index))
            .map(|(key, _)| key.clone())
            .unwrap_or_else(|| json!(index))
    }

    pub(super) fn choice_warning(&self, request: &AgentStep, goal: &AgentStep) -> Option<String> {
        if request.action != "setValue" || self.items.is_empty() {
            return None;
        }
        fn values(step: &AgentStep) -> &[Value] {
            step.args
                .first()
                .and_then(Value::as_array)
                .unwrap_or(&step.args)
        }
        let mut warnings = Vec::new();
        for (input, chosen) in values(request).iter().zip(values(goal)) {
            let Some(text) = input.as_str() else { continue };
            let Some(index) = (0..self.items.len()).find(|&i| self.choice_key(i) == *chosen) else {
                continue;
            };
            if !(input == chosen
                || chosen
                    .as_number()
                    .is_some_and(|number| number.to_string() == text))
                || crate::fold(&self.items[index]) == crate::fold(text)
            {
                continue;
            }
            if let Some(other) = self
                .items
                .iter()
                .position(|label| crate::fold(label) == crate::fold(text))
            {
                warnings.push(format!("{input} is the value of {}, which this step chose, and the label of the item with value {}.", json!(self.items[index]),self.choice_key(other)));
            }
        }
        (!warnings.is_empty()).then(|| warnings.join(" "))
    }

    fn choice(&self, arg: &Value) -> Result<Value, String> {
        let key_at = |i: usize| self.choice_key(i);
        let Some(text) = arg.as_str() else {
            if arg.is_number()
                && let Some(labels) = self.choice_labels.as_ref()
                && !labels.iter().any(|(key, _)| key == arg)
                && let Some((key, _)) = labels
                    .iter()
                    .find(|(key, _)| key.as_str() == Some(&arg.to_string()))
            {
                return Ok(key.clone());
            }
            return Ok(arg.clone());
        };
        if let Some(labels) = self.choice_labels.as_ref()
            && labels.iter().any(|(value, _)| value == arg)
        {
            return Ok(arg.clone());
        }
        if let Ok(n) = text.parse::<usize>()
            && n.to_string() == text
            && (0..self.items.len()).any(|i| key_at(i) == n)
        {
            return Ok(json!(n));
        }
        let needle = crate::fold(text);
        let mut matches = self.items.iter().enumerate().filter_map(|(i, label)| {
            let key = key_at(i);
            (self.enabled(&key) && crate::fold(label) == needle).then_some(key)
        });
        let Some(key) = matches.next() else {
            return Ok(arg.clone());
        };
        if let Some(other) = matches.next() {
            let keys = std::iter::once(key)
                .chain(std::iter::once(other))
                .chain(matches)
                .map(|key| key.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!("Ambiguous item label, use its value ({keys})"));
        }
        Ok(key)
    }
}

impl Component {
    pub(super) fn is_dialog(&self) -> bool {
        matches!(self.component.as_str(), "dialog" | "drawer")
    }

    pub(super) fn is_popup(&self) -> bool {
        self.component == "popup" || self.is_dialog()
    }

    pub(super) fn unavailable(&self, action: &str) -> String {
        if self.component == "file-input" && matches!(action, "setValue" | "addFiles") {
            return "This control takes files. Use the native chooser to add files.".into();
        }
        let actions = &self.state.actions;
        let available = if actions.is_empty() {
            "nothing".to_owned()
        } else {
            actions.join(", ")
        };
        let mut message = format!(
            "{} {} takes no {action} now. Available actions are {available}.",
            self.component, self.id
        );
        if actions.contains(&"press") && self.is_popup() {
            if self.state.items.is_empty() {
                message.push_str(
                    " Use press with a button label to open the popup and activate that button.",
                );
            } else {
                message.push_str(&format!(
                    " Use press with one of these button labels: {}.",
                    self.state.items.join(", ")
                ));
            }
        }
        message
    }

    pub(super) fn check_expectation(&self, args: &[Value]) -> Result<(), String> {
        let [expected] = args else {
            return Err("expect needs one value".into());
        };
        if self.state.accepts(expected) {
            return Ok(());
        }
        let row = self
            .state
            .properties
            .get("row")
            .filter(|row| row.is_string());
        let mut actual = &self.state.value;
        if let Some(text) = expected.as_str() {
            let term = words(text);
            if !term.is_empty() {
                let label = words(&self.label);
                let context = row.and_then(Value::as_str).map(words).unwrap_or_default();
                if format!(" {label} {context} ").contains(&format!(" {term} ")) {
                    return Ok(());
                }
                actual = row.unwrap_or(actual);
            }
        }
        let label = if self.label.is_empty() {
            &self.component
        } else {
            &self.label
        };
        Err(format!(
            "{label} ({}) is {actual}, not {expected}.",
            self.id
        ))
    }

    pub(super) fn action_alias<'a>(&'a self, request: &'a AgentStep) -> &'a str {
        match request.action.as_str() {
            "press" | "click" if self.component == "tabs" => "setValue",
            "press" | "click" if self.component == "accordion" => "open",
            "click" if self.state.actions.contains(&"press") => "press",
            "setValue"
                if !self.state.actions.contains(&"setValue")
                    && self.state.actions.contains(&"press")
                    && (self.is_popup() || !self.state.items.is_empty()) =>
            {
                "press"
            }
            action => action,
        }
    }

    pub(super) fn prepare(&self, request: &AgentStep) -> Result<AgentStep, String> {
        let mut goal = request.clone();
        goal.action = self.action_alias(request).to_owned();
        if goal.action == "press"
            && self.component == "button"
            && let [Value::String(text)] = goal.args.as_slice()
        {
            if !button_matches(&self.label, text) {
                return Err(format!("No button {text:?}. Buttons: {}.", self.label));
            }
            goal.args.clear();
        }
        let name = request
            .r#ref
            .rsplit_once('>')
            .map_or(request.r#ref.as_str(), |(_, name)| name.trim());
        if goal.action == "press" && self.is_dialog() && goal.args.len() > 1 {
            return Err("Expected a single dialog button name".into());
        }
        // When a trigger names the target and the argument names a button,
        // preserve both. Choosing the first trigger could act on another row.
        if goal.action == "press"
            && self.is_dialog()
            && self.state.properties.get("open") == Some(&Value::Bool(false))
            && let [Value::String(button)] = goal.args.as_slice()
            && self
                .state
                .items
                .iter()
                .any(|item| crate::fold(item) == crate::fold(name))
            && !self
                .state
                .items
                .iter()
                .any(|item| crate::fold(item) == crate::fold(button))
        {
            goal.args.push(Value::String(name.to_owned()));
        }
        if goal.action == "press"
            && goal.args.is_empty()
            && self.is_popup()
            && ((self.is_dialog()
                && self.state.properties.get("open") == Some(&Value::Bool(false)))
                || (!self.matches(&request.r#ref) && !self.matches(name)))
            && self
                .state
                .items
                .iter()
                .any(|s| crate::fold(s) == crate::fold(name))
        {
            goal.args.push(Value::String(name.to_owned()));
        }
        if goal.args.is_empty()
            && matches!(
                (self.component.as_str(), goal.action.as_str()),
                ("tabs", "setValue") | ("accordion", "open" | "close" | "toggle")
            )
        {
            let mut candidates = self
                .state
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| crate::fold(item) == crate::fold(name));
            let (index, _) = candidates.next().ok_or("Expected an item name")?;
            if candidates.next().is_some() {
                return Err("Ambiguous item name".into());
            }
            goal.args.push(self.state.choice_key(index));
        }
        if self.component == "command" && goal.action == "setPages" {
            match goal.args.as_mut_slice() {
                [name @ Value::String(_)] => *name = Value::Array(vec![name.take()]),
                [Value::Array(path)] if path.iter().all(Value::is_string) => {}
                _ => return Err("Expected a command page name or list of page names".into()),
            }
        }
        if self.component == "command" && goal.action == "run" {
            if goal.args.is_empty() {
                let highlighted = self
                    .state
                    .properties
                    .get("highlighted")
                    .and_then(Value::as_str)
                    .ok_or("No highlighted command")?;
                goal.args.push(json!(highlighted));
            }
            let [arg] = goal.args.as_mut_slice() else {
                return Err("Expected one command".into());
            };
            if !arg.is_string() {
                return Err("Expected a command name".into());
            }
            *arg = self.state.choice(arg)?;
        }
        if self.component == "tabs"
            && matches!(request.action.as_str(), "press" | "click")
            && let [Value::String(label)] = request.args.as_slice()
        {
            let folded = crate::fold(label);
            let mut matches = self
                .state
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| crate::fold(item) == folded);
            if let Some((index, _)) = matches.next() {
                if matches.next().is_some() {
                    return Err("Ambiguous tab label, use setValue with the key".into());
                }
                goal.args[0] = self.state.choice_key(index);
                return Ok(goal);
            }
        }
        let [arg] = goal.args.as_mut_slice() else {
            return Ok(goal);
        };
        let group = matches!(self.component.as_str(), "toggle-group" | "accordion");
        let choice = |input: &Value| {
            if group && let Some(index) = input.as_u64().and_then(|i| usize::try_from(i).ok()) {
                return self
                    .state
                    .choice_labels
                    .as_ref()
                    .and_then(|pairs| pairs.get(index))
                    .map(|(key, _)| key.clone())
                    .ok_or_else(|| "Unknown item index".to_string());
            }
            self.state.choice(input)
        };
        if matches!(self.component.as_str(), "tree" | "waterfall")
            && matches!(
                goal.action.as_str(),
                "setValue" | "setChecked" | "setExpanded" | "expand" | "collapse" | "press"
            )
        {
            // Resolve the same public keys that the native control will apply
            // before checking per-item marks, including changes to a whole set.
            let held = match goal.action.as_str() {
                "setChecked" => self.state.properties.get("checked"),
                "setExpanded" => self.state.properties.get("expanded"),
                "setValue" => Some(&self.state.value),
                _ => None,
            };
            let canonical = |value: &Value| {
                if !value.is_string()
                    || held.is_some_and(|old| {
                        old == value || old.as_array().is_some_and(|items| items.contains(value))
                    })
                {
                    Ok(value.clone())
                } else {
                    choice(value)
                }
            };
            if let Some(items) = arg.as_array_mut() {
                for item in items {
                    *item = canonical(item)?;
                }
            } else {
                *arg = canonical(arg)?;
            }
        }
        if self.component == "file-input"
            && goal.action == "removeFile"
            && let Some(name) = arg.as_str()
        {
            let mut matches = self
                .state
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.as_str() == name);
            let first = matches.next();
            if matches.next().is_some() {
                return Err("Ambiguous filename. Use the item's key.".into());
            }
            if let Some((index, _)) = first {
                *arg = self.state.choice_key(index);
            }
        }
        if goal.action == "setPage"
            && let Some(page) = arg.as_str()
        {
            *arg = json!(
                page.trim()
                    .parse::<usize>()
                    .map_err(|_| "Expected a page number")?
            );
        }
        if goal.action == "setValue"
            && self.state.properties.get("closedChoices") == Some(&Value::Bool(true))
        {
            let resolve = |arg: &Value| {
                let value = self.state.choice(arg)?;
                if (0..self.state.items.len()).any(|i| self.state.choice_key(i) == value) {
                    Ok(value)
                } else {
                    Err(format!("Unknown option {arg}"))
                }
            };
            if let Some(items) = arg.as_array_mut() {
                for item in items {
                    *item = resolve(item)?;
                }
            } else {
                *arg = resolve(arg)?;
            }
        }
        if goal.action == "setValue" {
            match self.component.as_str() {
                "input" | "textarea" if arg.is_number() && self.state.value.is_string() => {
                    *arg = Value::String(arg.to_string())
                }
                "number-input" | "slider" | "rating" if arg.is_string() => {
                    let number = arg
                        .as_str()
                        .unwrap()
                        .trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .ok_or("Expected a finite number")?;
                    *arg = json!(number);
                }
                "command" | "listbox" | "combobox" | "select" | "toggle-group" | "accordion"
                | "tabs" | "radio" | "radio-group" | "segmented-control" | "stepper"
                    if !arg.is_null() =>
                {
                    let state = &self.state;
                    if let Some(values) = arg.as_array_mut() {
                        if values.len() > 1
                            && state.properties.get("multiple") == Some(&Value::Bool(false))
                        {
                            return Err("Expected at most one item".into());
                        }
                        for item in values.iter_mut() {
                            *item = choice(item)?;
                        }
                    } else {
                        *arg = choice(arg)?;
                        if state.properties.get("multiple") == Some(&Value::Bool(true))
                            || group
                            || self.component == "listbox"
                        {
                            *arg = Value::Array(vec![arg.take()]);
                        }
                    }
                }
                _ => {}
            }
        } else if matches!(self.component.as_str(), "toggle-group" | "accordion")
            && matches!(goal.action.as_str(), "open" | "close" | "toggle")
        {
            *arg = choice(arg)?;
        }
        Ok(goal)
    }
}

impl Entry {
    pub(super) fn guarded<'a>(
        &self,
        info: &'a Component,
        request: &AgentStep,
        cx: &App,
    ) -> Cow<'a, Component> {
        let mut result = Cow::Borrowed(info);
        let contains = |value: &Value, key: &Value| {
            value == key || value.as_array().is_some_and(|items| items.contains(key))
        };
        let live = self
            .choice_marks
            .as_ref()
            .map_or_else(Vec::new, |marks| marks(cx));
        // A private replacement can release a held mark. Asking for every
        // marked write keeps the prompt independent of the hidden selection.
        if self.access.private() && (!self.marks.is_empty() || !live.is_empty()) {
            result.to_mut().confirm = Some("This action affects a private marked control.".into());
            return result;
        }
        for (key, prompt) in self.marks.iter().chain(&live) {
            let prior = contains(&info.state.value, key);
            let targeted = request.args.iter().any(|v| contains(v, key));
            let touches = match request.action.as_str() {
                "setValue" => prior != targeted,
                "setChecked" | "setExpanded"
                    if matches!(info.component.as_str(), "tree" | "waterfall") =>
                {
                    let field = if request.action == "setChecked" {
                        "checked"
                    } else {
                        "expanded"
                    };
                    info.state
                        .properties
                        .get(field)
                        .is_some_and(|old| contains(old, key))
                        != targeted
                }
                "collapseAll" if info.component == "waterfall" => info
                    .state
                    .properties
                    .get("expanded")
                    .is_some_and(|old| contains(old, key)),
                "expandAll" if info.component == "waterfall" => {
                    info.state
                        .properties
                        .get("expandableItems")
                        .is_some_and(|items| contains(items, key))
                        && !info
                            .state
                            .properties
                            .get("expanded")
                            .is_some_and(|old| contains(old, key))
                }
                "clear" | "closeAll" => prior,
                "selectAll" | "openAll" => !prior && info.state.enabled(key),
                "open" | "toggle" if !request.args.is_empty() => {
                    targeted
                        || prior
                            && info.state.properties.get("multiple") != Some(&Value::Bool(true))
                }
                _ => targeted,
            };
            if touches {
                let confirm = &mut result.to_mut().confirm;
                *confirm = Some(match confirm.take() {
                    Some(message) => format!("{message}\n{prompt}"),
                    None => prompt.clone(),
                });
            }
        }
        result
    }
}
