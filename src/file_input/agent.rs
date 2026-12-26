use super::{FileInputController, SelectedFile};
use crate::agent::{Control, State};
use gpui::{Context, SharedString};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::PathBuf,
};

/// Register the mounted file selection with a page agent using the root's
/// controller. Query returns filenames and opaque keys local to this binding.
/// A step may remove or clear files. Only the person can choose new files.
#[derive(Debug)]
pub struct FileInputBinding {
    label: SharedString,
    controller: FileInputController,
    keys: RefCell<FileKeys>,
}

#[derive(Debug, Default)]
struct FileKeys {
    next: u64,
    active: Vec<(u64, SelectedFile)>,
    pending: Option<PendingRemoval>,
}

#[derive(Debug)]
struct PendingRemoval {
    key: u64,
    value: Vec<SelectedFile>,
}

#[derive(Hash, PartialEq, Eq)]
struct FileIdentity {
    path: PathBuf,
    relative_path: Option<PathBuf>,
    mime_type: SharedString,
    size: u64,
}

impl From<&SelectedFile> for FileIdentity {
    fn from(file: &SelectedFile) -> Self {
        Self {
            path: file.path.clone(),
            relative_path: file.relative_path.clone(),
            mime_type: file.mime_type.clone(),
            size: file.size,
        }
    }
}

impl FileInputBinding {
    /// Use the same controller as the file input root.
    #[must_use]
    pub fn new(label: impl Into<SharedString>, controller: &FileInputController) -> Self {
        Self {
            label: label.into(),
            controller: controller.clone(),
            keys: Default::default(),
        }
    }

    fn files(&self) -> Vec<(u64, SelectedFile)> {
        let value = self.controller.get_value().unwrap_or_default();
        let mut keys = self.keys.borrow_mut();
        let delivered = if keys
            .pending
            .as_ref()
            .is_some_and(|pending| pending.value == value)
        {
            keys.pending.take().map(|pending| pending.key)
        } else {
            if !keys.active.iter().map(|(_, file)| file).eq(&value) {
                keys.pending = None;
            }
            None
        };
        let active = std::mem::take(&mut keys.active);
        let mut previous: HashMap<FileIdentity, VecDeque<_>> = HashMap::new();
        for (key, file) in &active {
            if Some(*key) != delivered {
                previous.entry(file.into()).or_default().push_back(*key);
            }
        }
        keys.active = value
            .into_iter()
            .map(|file| {
                let key = previous
                    .get_mut(&FileIdentity::from(&file))
                    .and_then(VecDeque::pop_front)
                    .unwrap_or_else(|| {
                        keys.next += 1;
                        keys.next
                    });
                (key, file)
            })
            .collect();
        keys.active.clone()
    }

    fn disabled(&self) -> bool {
        self.controller
            .0
            .instance()
            .is_none_or(|api| api.disabled())
    }
}

impl Control for FileInputBinding {
    fn name(&self) -> (&str, &str) {
        ("file-input", &self.label)
    }

    fn inspect(&self) -> State {
        let choices: Vec<_> = self
            .files()
            .into_iter()
            .map(|(key, file)| (json!(key), file.name().to_owned()))
            .collect();
        let mut state = State {
            value: Value::Array(choices.iter().map(|(key, _)| key.clone()).collect()),
            items: choices.iter().map(|(_, name)| name.clone()).collect(),
            choice_labels: Some(choices),
            ..Default::default()
        };
        if self.disabled() {
            state.properties.insert("disabled".into(), json!(true));
        } else {
            state.actions = vec!["removeFile", "clear"];
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.disabled() {
            return Err("File input is unavailable".into());
        }
        let accepted = match (action, args) {
            ("clear", []) => {
                self.files().is_empty() || self.controller.clear(Default::default(), cx)
            }
            ("removeFile", [key]) => {
                let files = self.files();
                let Some(index) = files.iter().position(|(id, _)| Some(*id) == key.as_u64()) else {
                    let names = files
                        .iter()
                        .map(|(_, file)| file.name())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(format!("Unknown file. Current files: {names}."));
                };
                let mut files = files;
                let (key, _) = files.remove(index);
                let value: Vec<_> = files.into_iter().map(|(_, file)| file).collect();
                let accepted = self
                    .controller
                    .set_value(value.clone(), Default::default(), cx);
                if accepted {
                    self.keys.get_mut().pending = Some(PendingRemoval { key, value });
                }
                accepted
            }
            _ => return Err("Expected clear or removeFile with one file key".into()),
        };
        if !accepted {
            return Err(format!("{action} on {} didn't take.", self.label));
        }
        cx.notify();
        Ok(())
    }
}
