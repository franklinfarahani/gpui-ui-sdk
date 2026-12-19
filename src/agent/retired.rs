use super::{Access, Component, Entry, State};
use std::collections::VecDeque;

#[derive(Debug, Default)]
pub(super) struct Retired {
    identities: VecDeque<Identity>,
    pub(super) fields: VecDeque<(u64, Component)>,
}

#[derive(Debug)]
struct Identity {
    kind: String,
    label: String,
    row: String,
    refs: VecDeque<String>,
    generation: u64,
}

impl Retired {
    pub(super) fn take(&mut self, kind: &str, label: &str, row: &str) -> Option<String> {
        let index = self
            .identities
            .iter()
            .position(|i| i.kind == kind && i.label == label && i.row == row)?;
        let id = self.identities[index].refs.pop_front()?;
        if self.identities[index].refs.is_empty() {
            self.identities.remove(index);
        }
        self.fields.retain(|(_, info)| info.id != id);
        Some(id)
    }

    pub(super) fn forget(&mut self, id: &str) {
        self.fields.retain(|(_, info)| info.id != id);
        self.identities.retain_mut(|item| {
            item.refs.retain(|other| other != id);
            !item.refs.is_empty()
        });
    }

    pub(super) fn remember(&mut self, key: u64, entry: Entry, generation: u64) {
        if !entry.shown.get()
            || entry.access == Access::Secret
            || matches!(
                entry.info.component.as_str(),
                "password" | "password-input" | "otp-input"
            )
        {
            return;
        }
        let mut info = entry.info;
        if !info.label.is_empty()
            && info.section.is_empty()
            && entry.parent.is_none()
            && entry.layer.is_none()
            && entry.access == Access::Interactive
            && entry.marks.is_empty()
        {
            let mut refs = self
                .identities
                .iter()
                .position(|i| {
                    i.kind == info.component && i.label == info.label && i.row == entry.row
                })
                .and_then(|i| self.identities.remove(i))
                .filter(|i| i.generation == generation)
                .map(|i| i.refs)
                .unwrap_or_default();
            refs.push_back(info.id.clone());
            self.identities.push_back(Identity {
                kind: info.component.clone(),
                label: info.label.clone(),
                row: entry.row.clone(),
                refs,
                generation,
            });
            if self.identities.len() > 500 {
                self.identities.pop_front();
            }
        }
        let field = info.state.field();
        if field == "open"
            || (field == "value"
                && info.state.value.is_null()
                && !info.state.actions.contains(&"setValue"))
        {
            return;
        }
        info.off_page = true;
        info.confirm = None;
        let value = info.state.value;
        info.state = State::default();
        if field != "value" {
            info.state.properties.insert(field.into(), value.clone());
        }
        if !entry.row.is_empty() {
            info.state.properties.insert("row".into(), entry.row.into());
        }
        info.state.value = value;
        self.fields.push_back((key, info));
        if self.fields.len() > 50 {
            self.fields.pop_front();
        }
    }
}
