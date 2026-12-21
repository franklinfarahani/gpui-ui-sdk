use super::{FileInputController, SelectedFile};
use crate::agent::{Control, State};
use gpui::{Context, SharedString};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashMap, path::PathBuf};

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
    active: HashMap<PathBuf, u64>,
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
        // Native file_key is the full path. Keep it out of every public snapshot.
        let mut keys = self.keys.borrow_mut();
        let previous = std::mem::take(&mut keys.active);
        self.controller
            .get_value()
            .unwrap_or_default()
            .into_iter()
            .map(|file| {
                let key = previous.get(&file.path).copied().unwrap_or_else(|| {
                    keys.next += 1;
                    keys.next
                });
                keys.active.insert(file.path.clone(), key);
                (key, file)
            })
            .collect()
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
                let Some((_, file)) = files.iter().find(|(id, _)| Some(*id) == key.as_u64()) else {
                    let names = files
                        .iter()
                        .map(|(_, file)| file.name())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(format!("Unknown file. Current files: {names}."));
                };
                self.controller.remove_file(file, Default::default(), cx)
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
