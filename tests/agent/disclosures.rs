//! Disclosure targets for Agent routing tests that do not mount a UI.
use gpui::{Context, SharedString};
use gpui_ui_sdk::{
    agent::{Control, State},
    collapsible::{CollapsibleApi, CollapsibleOptions},
    kernel::{PrimitiveInstance, define_primitive},
};
use serde_json::{Value, json};
use std::rc::Rc;

pub(super) struct Disclosure {
    label: SharedString,
    primitive: Rc<PrimitiveInstance<CollapsibleApi>>,
}

impl Disclosure {
    pub(super) fn new(label: impl Into<SharedString>, open: bool) -> Self {
        let label = label.into();
        let mut options = CollapsibleOptions::default();
        options.default_open = open;
        Self {
            primitive: define_primitive::<CollapsibleApi>().create(label.clone(), options),
            label,
        }
    }

    pub(super) fn controlled(self, request: impl Fn(bool) + 'static) -> Self {
        let mut options = (*self.primitive.context().options()).clone();
        options.open = Some(self.is_open());
        options.on_open_change = Some(Rc::new(move |open, _| request(open)));
        self.primitive.set_options(options);
        self
    }

    pub(super) fn is_open(&self) -> bool {
        self.primitive.is_open()
    }

    pub(super) fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        let mut options = (*self.primitive.context().options()).clone();
        options.open = Some(open);
        self.primitive.set_options(options);
        cx.notify();
    }
}

impl Control for Disclosure {
    fn name(&self) -> (&str, &str) {
        ("collapsible", &self.label)
    }

    fn inspect(&self) -> State {
        let open = self.is_open();
        State {
            value: json!(open),
            actions: vec!["setOpen", "open", "close", "toggle"],
            properties: [
                ("open".into(), json!(open)),
                ("disabled".into(), json!(false)),
            ]
            .into(),
            ..Default::default()
        }
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let open = match (action, args) {
            ("setOpen", [value]) => value.as_bool().ok_or("Expected a boolean")?,
            ("open", []) => true,
            ("close", []) => false,
            ("toggle", []) => !self.is_open(),
            _ => return Err("Unknown disclosure action".into()),
        };
        if self.primitive.set_open(open, Default::default(), cx) {
            cx.notify();
            Ok(())
        } else {
            Err("Collapsible change was refused".into())
        }
    }
}

pub(super) struct Sections<const N: usize> {
    label: &'static str,
    items: [(&'static str, &'static str, bool); N],
    open: Vec<&'static str>,
    controlled: bool,
    multiple: bool,
}

impl<const N: usize> Sections<N> {
    pub(super) fn new(label: &'static str, items: [(&'static str, &'static str, bool); N]) -> Self {
        Self {
            label,
            items,
            open: Vec::new(),
            controlled: false,
            multiple: false,
        }
    }

    pub(super) fn controlled_multiple(mut self) -> Self {
        self.controlled = true;
        self.multiple = true;
        self
    }

    pub(super) fn open_items(&self) -> &[&'static str] {
        &self.open
    }

    pub(super) fn set_open_items(
        &mut self,
        keys: impl IntoIterator<Item = &'static str>,
        cx: &mut Context<Self>,
    ) {
        self.open = keys.into_iter().collect();
        cx.notify();
    }

    fn key(&self, arg: &Value) -> Result<&'static str, String> {
        let text = arg.as_str().ok_or("Expected a section key or label")?;
        let direct = self.items.iter().find(|(key, _, _)| *key == text);
        if let Some((key, _, disabled)) = direct {
            return if *disabled {
                Err("The section is disabled".into())
            } else {
                Ok(*key)
            };
        }
        let mut matches = self
            .items
            .iter()
            .filter(|(_, label, disabled)| !disabled && label.eq_ignore_ascii_case(text));
        if let Some((key, _, _)) = matches.next()
            && matches.next().is_none()
        {
            return Ok(*key);
        }
        Err("Unknown or ambiguous section".into())
    }
}

impl<const N: usize> Control for Sections<N> {
    fn name(&self) -> (&str, &str) {
        ("accordion", self.label)
    }

    fn inspect(&self) -> State {
        let mut actions = vec!["setValue", "open", "close", "toggle", "closeAll"];
        if self.multiple {
            actions.push("openAll");
        }
        State {
            value: json!(self.open),
            actions,
            choice_labels: Some(
                self.items
                    .iter()
                    .map(|(key, label, _)| (json!(key), (*label).to_owned()))
                    .collect(),
            ),
            items: self
                .items
                .iter()
                .map(|(_, label, _)| (*label).to_owned())
                .collect(),
            properties: [
                ("multiple".into(), json!(self.multiple)),
                ("disabled".into(), json!(false)),
                (
                    "disabledItems".into(),
                    json!(
                        self.items
                            .iter()
                            .filter_map(|(key, _, disabled)| disabled.then_some(key))
                            .collect::<Vec<_>>()
                    ),
                ),
            ]
            .into(),
            ..Default::default()
        }
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut next = self.open.clone();
        match (action, args) {
            ("openAll", []) if self.multiple => {
                for (key, _, disabled) in self.items {
                    if !disabled && !next.contains(&key) {
                        next.push(key);
                    }
                }
            }
            ("closeAll", []) => next.clear(),
            ("setValue", [Value::Array(values)]) => {
                next = values
                    .iter()
                    .map(|value| self.key(value))
                    .collect::<Result<Vec<_>, _>>()?;
                if !self.multiple {
                    next.truncate(1);
                }
            }
            ("open" | "close" | "toggle", [arg]) => {
                let key = self.key(arg)?;
                let open = action == "open" || action == "toggle" && !next.contains(&key);
                if open {
                    if !self.multiple {
                        next.clear();
                    }
                    if !next.contains(&key) {
                        next.push(key);
                    }
                } else {
                    next.retain(|item| *item != key);
                }
            }
            _ => return Err("Unknown accordion action".into()),
        }
        if !self.controlled {
            self.set_open_items(next, cx);
        }
        Ok(())
    }
}
