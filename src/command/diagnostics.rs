//! Development reporting for the three independently controlled Command fields.
use super::*;
use crate::kernel::dev::{
    self,
    events::{self, Write},
};

impl CommandOptions {
    pub(super) fn instance(&self, id: &str, action: &str) {
        let fields = [
            ("value", self.value.is_some()),
            ("query", self.query.is_some()),
            ("pages", self.pages.is_some()),
        ];
        let controlled: Vec<_> = fields
            .into_iter()
            .filter_map(|(name, held)| held.then_some(name))
            .collect();
        events::instance("command", id, action, &controlled);
    }
}

impl Drop for Command {
    fn drop(&mut self) {
        self.options.instance(&self.id, "destroy");
    }
}

pub(super) struct Field {
    pub id: SharedString,
    pub key: &'static str,
    pub debug: bool,
    pub controlled: bool,
}

impl Field {
    pub(super) fn proposal(
        &self,
        reason: CommandValueChangeReason,
        source: ChangeSource,
        value: impl FnOnce() -> serde_json::Value,
    ) -> impl FnOnce(bool) + '_ {
        let write = Write {
            component: "command",
            id: &self.id,
            key: self.key,
            reason: match reason {
                CommandValueChangeReason::Back => ChangeReason::Back,
                CommandValueChangeReason::EscapeKey => ChangeReason::EscapeKey,
                CommandValueChangeReason::Imperative => ChangeReason::Imperative,
                CommandValueChangeReason::InputChange => ChangeReason::InputChange,
                CommandValueChangeReason::ItemHover => ChangeReason::ItemHover,
                CommandValueChangeReason::ItemPress => ChangeReason::ItemPress,
                CommandValueChangeReason::ItemRemoved => ChangeReason::ItemRemoved,
                CommandValueChangeReason::ListNavigation => ChangeReason::ListNavigation,
                CommandValueChangeReason::Shortcut => ChangeReason::Shortcut,
            },
            source,
        };
        let change = dev::enabled().then(value);
        if let Some(value) = &change {
            write.trace(self.debug, value);
        }
        move |canceled| {
            if let Some(value) = change {
                write.change(value, canceled, self.controlled);
            }
        }
    }
}
