use super::{FormControl, FormValue, Violation};
use gpui::{
    App, Context, EventEmitter, ExternalPaths, FocusHandle, Focusable, PathPromptOptions, Role,
    SharedString, Window, div, prelude::*, px, rgb,
};
use std::{
    collections::HashMap,
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// A selected file whose contents are held in memory.
#[derive(Clone, PartialEq, Eq)]
pub struct InMemoryFile {
    /// Suggested file name.
    pub name: SharedString,
    /// MIME type of the encoded contents.
    pub mime_type: SharedString,
    /// Encoded file contents.
    pub bytes: Arc<[u8]>,
}

impl fmt::Debug for InMemoryFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InMemoryFile")
            .field("name", &self.name)
            .field("mime_type", &self.mime_type)
            .field("size", &self.bytes.len())
            .finish()
    }
}

/// Preferred camera for a capture request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileCapture {
    /// Use the platform's default camera.
    Default,
    /// Prefer the camera facing the user.
    User,
    /// Prefer the camera facing away from the user.
    Environment,
}

type CaptureAdapter =
    Rc<dyn Fn(FileCapture, &mut App) -> gpui::Task<Result<Option<Vec<gpui::Image>>, SharedString>>>;

static NEXT_MEMORY_FILE: AtomicU64 = AtomicU64::new(0);

/// Metadata for a file selected on the local machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedFile {
    /// A platform path, or a selection identifier for an in-memory file.
    pub path: PathBuf,
    /// A path relative to the selected directory's parent, when applicable.
    pub relative_path: Option<PathBuf>,
    /// MIME type, empty when unknown.
    pub mime_type: SharedString,
    /// File size in bytes.
    pub size: u64,
}

impl SelectedFile {
    /// Returns the file name as display text.
    #[must_use]
    pub fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
    }

    /// Returns the path within a picked directory, or the bare file name.
    #[must_use]
    pub fn relative_path(&self) -> &Path {
        self.relative_path
            .as_deref()
            .or_else(|| self.path.file_name().map(Path::new))
            .unwrap_or_else(|| Path::new(""))
    }
}

/// Why a file was rejected.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FileRejectionReason {
    /// `"file-type"`: it matches nothing in `accept`.
    #[doc(alias = "file-type")]
    FileType,
    /// `"file-too-large"`: it's bigger than `max_size`.
    #[doc(alias = "file-too-large")]
    FileTooLarge,
    /// `"file-too-small"`: it's smaller than `min_size`.
    #[doc(alias = "file-too-small")]
    FileTooSmall,
    /// `"too-many-files"`: more files came than `max_files` allows, or more
    /// than one without `multiple`.
    #[doc(alias = "too-many-files")]
    TooManyFiles,
    /// Any other string, such as one from `validate`, which is its own reason.
    ///
    /// Upstream types the reasons as `FileRejectionReason | (string & {})`.
    /// A Rust enum can't also be any string, so the open half is this variant.
    Other(SharedString),
}

/// A file rejected during selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRejection {
    /// The rejected path.
    pub path: PathBuf,
    /// Every reason, in the order they're checked: type, size, `validate`,
    /// then the count.
    pub reasons: Vec<FileRejectionReason>,
}

type FileValidator = Box<dyn Fn(&SelectedFile, &[SelectedFile]) -> Option<SharedString>>;

/// Rules for file selection and validation.
#[derive(Default)]
pub struct FileInputOptions {
    /// Initial selection to restore on reset.
    pub default_value: Vec<SelectedFile>,
    /// Comma-separated extensions, MIME types, or MIME wildcards.
    pub accept: String,
    /// Appends accepted files to the current selection.
    pub multiple: bool,
    /// Selects and expands directories, enabling multiple selection.
    pub directory: bool,
    /// Maximum number of files in the current selection.
    pub max_files: Option<usize>,
    /// Maximum file size in bytes.
    pub max_size: Option<u64>,
    /// Minimum file size in bytes.
    pub min_size: Option<u64>,
    /// An additional rejection check, given the files already accepted in the batch.
    pub validate: Option<FileValidator>,
    /// Requires a file for submission.
    pub required: bool,
    /// Prevents interaction, validation, and submission.
    pub disabled: bool,
}

impl std::fmt::Debug for FileInputOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileInputOptions")
            .field("default_value", &self.default_value)
            .field("accept", &self.accept)
            .field("multiple", &self.multiple)
            .field("directory", &self.directory)
            .field("max_files", &self.max_files)
            .field("max_size", &self.max_size)
            .field("min_size", &self.min_size)
            .field("required", &self.required)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// The operation producing a file change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileChangeReason {
    /// A native file or directory picker.
    Pick,
    /// A platform file drop.
    Drop,
    /// Files pasted from the platform clipboard.
    Paste,
    /// A remove button.
    Remove,
    /// A direct API call.
    Imperative,
    /// A form reset.
    Reset,
}

/// The result of a file selection operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChanged {
    /// The selection after the operation.
    pub value: Vec<SelectedFile>,
    /// Files that joined the selection.
    pub added: Vec<SelectedFile>,
    /// Files that left the selection.
    pub removed: Vec<SelectedFile>,
    /// Files that did not pass validation.
    pub rejected: Vec<FileRejection>,
    /// What triggered the operation.
    pub reason: FileChangeReason,
}

/// Rejections from a batch, including batches that changed no selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilesRejected {
    /// The operation that supplied the files.
    pub reason: FileChangeReason,
    /// The files that failed the selection rules.
    pub rejected: Vec<FileRejection>,
}

type FileApproval = Box<dyn Fn(&FileChanged) -> bool>;

/// A native file picker, drop zone, and removable list of selected files.
pub struct FileInput {
    label: SharedString,
    options: FileInputOptions,
    focus: FocusHandle,
    value: Vec<SelectedFile>,
    controlled: bool,
    has_default: bool,
    form_disabled: bool,
    pending_value: Vec<SelectedFile>,
    remove_focus: Vec<FocusHandle>,
    active_item: Option<FocusHandle>,
    removed_item: Option<(FocusHandle, usize)>,
    picking: bool,
    pending: Option<gpui::Task<()>>,
    announcement: SharedString,
    before_change: Option<FileApproval>,
    memory_files: HashMap<PathBuf, InMemoryFile>,
    capture: Option<(FileCapture, CaptureAdapter)>,
    paste_target: Option<gpui::Subscription>,
}

impl std::fmt::Debug for FileInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileInput")
            .field("label", &self.label)
            .field("options", &self.options)
            .field("focus", &self.focus)
            .field("value", &self.value)
            .field("controlled", &self.controlled)
            .field("has_default", &self.has_default)
            .field("form_disabled", &self.form_disabled)
            .field("pending_value", &self.pending_value)
            .field("remove_focus", &self.remove_focus)
            .field("active_item", &self.active_item)
            .field("removed_item", &self.removed_item)
            .field("picking", &self.picking)
            .field("pending", &self.pending)
            .field("announcement", &self.announcement)
            .field("memory_files", &self.memory_files)
            .field("paste_target", &self.paste_target)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<FileChanged> for FileInput {}
impl EventEmitter<FilesRejected> for FileInput {}

impl FileInput {
    /// Creates a file input with its default selection.
    pub fn new(
        label: impl Into<SharedString>,
        options: FileInputOptions,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = options.default_value.clone();
        let remove_focus = value
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        Self {
            label: label.into(),
            has_default: !options.default_value.is_empty(),
            options,
            focus: cx.focus_handle().tab_stop(true),
            value,
            controlled: false,
            form_disabled: false,
            pending_value: Vec::new(),
            remove_focus,
            active_item: None,
            removed_item: None,
            picking: false,
            pending: None,
            announcement: "".into(),
            before_change: None,
            memory_files: HashMap::new(),
            capture: None,
            paste_target: None,
        }
    }

    /// Sets the owner-provided selection. Later actions emit proposals until synced.
    #[must_use]
    pub fn controlled_value(mut self, value: Vec<SelectedFile>, cx: &mut Context<Self>) -> Self {
        self.sync_value(value, cx);
        self
    }

    /// Applies the latest owner-provided selection silently.
    pub fn sync_value(&mut self, value: Vec<SelectedFile>, cx: &mut Context<Self>) -> bool {
        if !self.has_file_bytes(&value) {
            return false;
        }
        self.controlled = true;
        self.pending_value.clear();
        self.apply_value(value, cx);
        cx.notify();
        true
    }

    /// Sets the current reset default, including an explicit empty default.
    pub fn set_default_value(&mut self, value: Vec<SelectedFile>) {
        self.options.default_value = value;
        self.has_default = true;
        self.retain_selected_bytes();
    }

    /// Disables interaction and form participation through an enclosing form group.
    pub fn set_form_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.form_disabled != disabled {
            self.form_disabled = disabled;
            if disabled {
                self.pending.take();
                self.picking = false;
            }
            cx.notify();
        }
    }

    fn disabled(&self) -> bool {
        self.options.disabled || self.form_disabled
    }

    /// Installs a callback that approves or cancels selection changes.
    #[must_use]
    pub fn on_before_change(mut self, approve: impl Fn(&FileChanged) -> bool + 'static) -> Self {
        self.before_change = Some(Box::new(approve));
        self
    }

    /// Uses a host-provided camera adapter when the picker is opened.
    /// The adapter returns encoded images or `None` when capture is cancelled.
    #[must_use]
    pub fn with_capture(
        mut self,
        camera: FileCapture,
        capture: impl Fn(
            FileCapture,
            &mut App,
        ) -> gpui::Task<Result<Option<Vec<gpui::Image>>, SharedString>>
        + 'static,
    ) -> Self {
        self.capture = Some((camera, Rc::new(capture)));
        self
    }

    /// Takes file pastes while the given control or one of its descendants has focus.
    /// The target may be resolved lazily. Pass a resolver returning `None` to clear it.
    pub fn set_paste_target(
        &mut self,
        target: impl Fn(&App) -> Option<FocusHandle> + 'static,
        cx: &mut Context<Self>,
    ) {
        let input = cx.weak_entity();
        self.paste_target = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if window.default_prevented()
                || !is_file_paste(&event.keystroke)
                || !target(cx).is_some_and(|target| target.contains_focused(window, cx))
            {
                return;
            }
            let handled = input.update(cx, |input, cx| {
                input.focus.is_rendered(window) && input.paste_from_clipboard(cx)
            });
            if handled.is_ok_and(|handled| handled) {
                window.prevent_default();
                cx.stop_propagation();
            }
        }));
    }

    /// Returns the in-memory contents of a selected file, if it has no local path.
    #[must_use]
    pub fn in_memory_file(&self, file: &SelectedFile) -> Option<&InMemoryFile> {
        self.memory_files.get(&file.path)
    }

    /// Returns the selected file metadata.
    #[must_use]
    pub fn value(&self) -> &[SelectedFile] {
        &self.value
    }

    /// Opens the platform's file chooser. A cancelled prompt keeps the selection.
    pub fn pick(&mut self, cx: &mut Context<Self>) {
        if self.disabled() || self.picking {
            return;
        }
        self.picking = true;
        cx.notify();
        if !self.options.directory
            && let Some((camera, capture)) = &self.capture
        {
            let request = capture(*camera, cx);
            self.pending = Some(cx.spawn(async move |this, cx| {
                let result = request.await;
                let _ = this.update(cx, |this, cx| {
                    this.picking = false;
                    match result {
                        Ok(Some(images)) => this.receive_images(images, FileChangeReason::Pick, cx),
                        Ok(None) => {}
                        Err(_) => this.announcement = "Could not capture a file.".into(),
                    }
                    cx.notify();
                });
            }));
            return;
        }
        let directory = self.options.directory;
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: !directory,
            directories: directory,
            multiple: self.multiple(),
            prompt: Some(self.label.clone()),
        });
        self.pending = Some(cx.spawn(async move |this, cx| {
            let result = match prompt.await {
                Ok(Ok(Some(paths))) => Some(
                    cx.background_executor()
                        .spawn(async move { collect_paths(paths, directory) })
                        .await,
                ),
                Ok(Ok(None)) => None,
                _ => {
                    let _ = this.update(cx, |this, cx| {
                        this.announcement = "Could not open the file chooser.".into();
                        cx.notify();
                    });
                    None
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.picking = false;
                if let Some(files) = result {
                    this.receive_batch(files, FileChangeReason::Pick, cx);
                }
                cx.notify();
            });
        }));
    }

    /// Accepts native file paths or encoded images from a clipboard item.
    /// Returns true when the clipboard contained files for this input to handle.
    pub fn paste_files(&mut self, item: &gpui::ClipboardItem, cx: &mut Context<Self>) -> bool {
        if self.disabled() || self.picking {
            return false;
        }
        let paths: Vec<_> = item
            .entries
            .iter()
            .filter_map(|entry| match entry {
                gpui::ClipboardEntry::ExternalPaths(files) => Some(files.paths()),
                _ => None,
            })
            .flatten()
            .cloned()
            .collect();
        if !paths.is_empty() {
            self.load_paths(paths, FileChangeReason::Paste, cx);
            return true;
        }
        let images = item
            .entries
            .iter()
            .filter_map(|entry| match entry {
                gpui::ClipboardEntry::Image(image) => Some(image.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        if images.is_empty() {
            return false;
        }
        self.receive_images(images, FileChangeReason::Paste, cx);
        true
    }

    fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) -> bool {
        !self.disabled()
            && !self.picking
            && cx
                .read_from_clipboard()
                .is_some_and(|item| self.paste_files(&item, cx))
    }

    fn receive_images(
        &mut self,
        images: Vec<gpui::Image>,
        reason: FileChangeReason,
        cx: &mut Context<Self>,
    ) {
        let files = images
            .into_iter()
            .map(|image| {
                let name = format!("image.{}", image.format.extension());
                let id = NEXT_MEMORY_FILE.fetch_add(1, Ordering::Relaxed);
                let path = PathBuf::from(format!(":in-memory-file:{id}")).join(&name);
                let file = SelectedFile {
                    path: path.clone(),
                    relative_path: None,
                    mime_type: image.format.mime_type().into(),
                    size: image.bytes.len() as u64,
                };
                self.memory_files.insert(
                    path,
                    InMemoryFile {
                        name: name.into(),
                        mime_type: file.mime_type.clone(),
                        bytes: image.bytes.into(),
                    },
                );
                Ok(file)
            })
            .collect();
        self.receive_batch(files, reason, cx);
        self.retain_selected_bytes();
    }

    fn retain_selected_bytes(&mut self) {
        self.memory_files.retain(|path, _| {
            self.value
                .iter()
                .chain(&self.pending_value)
                .chain(&self.options.default_value)
                .any(|file| &file.path == path)
        });
    }

    /// Resolves local paths using filesystem metadata and adds the accepted files.
    pub fn receive_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.load_paths(paths, FileChangeReason::Imperative, cx);
    }

    fn load_paths(
        &mut self,
        paths: Vec<PathBuf>,
        reason: FileChangeReason,
        cx: &mut Context<Self>,
    ) {
        if self.disabled() || self.picking || paths.is_empty() {
            return;
        }
        self.picking = true;
        let directory = self.options.directory;
        self.pending = Some(cx.spawn(async move |this, cx| {
            let batch = cx
                .background_executor()
                .spawn(async move { collect_paths(paths, directory) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.picking = false;
                this.receive_batch(batch, reason, cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Validates a batch of pre-resolved files against the configured rules.
    pub fn receive_files(&mut self, files: Vec<SelectedFile>, cx: &mut Context<Self>) -> bool {
        self.receive_batch(
            files.into_iter().map(Ok).collect(),
            FileChangeReason::Imperative,
            cx,
        )
    }

    /// Replaces the selection with externally managed values. In-memory file
    /// identifiers expire when their contents leave the selection.
    pub fn set_value(&mut self, value: Vec<SelectedFile>, cx: &mut Context<Self>) -> bool {
        !self.disabled() && self.commit(value, Vec::new(), FileChangeReason::Imperative, cx)
    }

    /// Removes a selected file by path.
    pub fn remove(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        self.remove_with_reason(path, FileChangeReason::Imperative, cx)
    }

    /// Clears the current selection.
    pub fn clear(&mut self, cx: &mut Context<Self>) -> bool {
        self.set_value(Vec::new(), cx)
    }

    fn remove_with_reason(
        &mut self,
        path: &Path,
        reason: FileChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.disabled() || !self.value.iter().any(|file| file.path == path) {
            return false;
        }
        let value = self
            .value
            .iter()
            .filter(|file| file.path != path)
            .cloned()
            .collect();
        self.commit(value, Vec::new(), reason, cx)
    }

    fn remove_item(
        &mut self,
        index: usize,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(focus) = self.remove_focus.get(index).cloned() else {
            return;
        };
        let had_focus = focus.is_focused(window);
        if self.remove_with_reason(path, FileChangeReason::Remove, cx) && had_focus {
            if self.controlled {
                self.removed_item = Some((focus, index));
            } else {
                self.focus_after_removal(index, window, cx);
            }
        }
    }

    fn focus_after_removal(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let next = self
            .remove_focus
            .get(index)
            .or_else(|| self.remove_focus.last());
        self.active_item = next.cloned();
        next.unwrap_or(&self.focus).focus(window, cx);
    }

    fn multiple(&self) -> bool {
        self.options.multiple || self.options.directory
    }

    fn remaining_capacity(&self) -> usize {
        let max = self.options.max_files.unwrap_or(usize::MAX);
        if self.multiple() {
            max.saturating_sub(self.value.len())
        } else {
            max.min(1)
        }
    }

    fn receive_batch(
        &mut self,
        files: Vec<Result<SelectedFile, FileRejection>>,
        reason: FileChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.disabled() {
            return false;
        }
        let multiple = self.multiple();
        let limit = self.remaining_capacity();
        let mut accepted = Vec::new();
        let mut rejected = Vec::new();
        let tokens = accept_tokens(&self.options.accept);
        for file in files {
            let file = match file {
                Ok(file) => file,
                Err(rejection) => {
                    rejected.push(rejection);
                    continue;
                }
            };
            if multiple
                && self
                    .value
                    .iter()
                    .chain(accepted.iter())
                    .any(|existing| existing.path == file.path)
            {
                continue;
            }
            let mut reasons = Vec::new();
            if !tokens.is_empty() && !accepts(&file, &tokens) {
                reasons.push(FileRejectionReason::FileType);
            }
            if self.options.max_size.is_some_and(|max| file.size > max) {
                reasons.push(FileRejectionReason::FileTooLarge);
            }
            if self.options.min_size.is_some_and(|min| file.size < min) {
                reasons.push(FileRejectionReason::FileTooSmall);
            }
            if reasons.is_empty()
                && let Some(reason) = self
                    .options
                    .validate
                    .as_ref()
                    .and_then(|validate| validate(&file, &accepted))
                && !reason.is_empty()
            {
                reasons.push(FileRejectionReason::Other(reason));
            }
            if reasons.is_empty() && accepted.len() >= limit {
                reasons.push(FileRejectionReason::TooManyFiles);
            }
            if reasons.is_empty() {
                accepted.push(file);
            } else {
                rejected.push(FileRejection {
                    path: file.path,
                    reasons,
                });
            }
        }
        let mut value = if multiple || accepted.is_empty() {
            self.value.clone()
        } else {
            Vec::new()
        };
        value.extend(accepted);
        self.commit(value, rejected, reason, cx)
    }

    fn commit(
        &mut self,
        value: Vec<SelectedFile>,
        rejected: Vec<FileRejection>,
        reason: FileChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.has_file_bytes(&value) {
            return false;
        }
        let added = value
            .iter()
            .filter(|file| !self.value.contains(file))
            .cloned()
            .collect::<Vec<_>>();
        let removed = self
            .value
            .iter()
            .filter(|file| !value.contains(file))
            .cloned()
            .collect::<Vec<_>>();
        let changed = self.value != value;
        let change = FileChanged {
            value,
            added,
            removed,
            rejected,
            reason,
        };
        let approved = !changed
            || self
                .before_change
                .as_ref()
                .is_none_or(|approve| approve(&change));
        if changed && approved {
            if self.controlled {
                self.pending_value.clone_from(&change.value);
                self.retain_selected_bytes();
            } else {
                self.apply_value(change.value.clone(), cx);
            }
            cx.emit(change.clone());
        }
        if !change.rejected.is_empty() {
            cx.emit(FilesRejected {
                reason,
                rejected: change.rejected.clone(),
            });
        }
        if approved && let Some(message) = describe_change(&change) {
            self.announcement = message.into();
            cx.notify();
        }
        changed && approved
    }

    fn has_file_bytes(&self, value: &[SelectedFile]) -> bool {
        !value.iter().any(|file| {
            file.path
                .components()
                .next()
                .and_then(|part| part.as_os_str().to_str())
                .is_some_and(|name| name.starts_with(":in-memory-file:"))
                && !self.memory_files.contains_key(&file.path)
        })
    }

    fn apply_value(&mut self, value: Vec<SelectedFile>, cx: &mut Context<Self>) {
        let mut existing = self
            .value
            .iter()
            .zip(self.remove_focus.drain(..))
            .map(|(file, focus)| (file, Some(focus)))
            .collect::<Vec<_>>();
        self.remove_focus = value
            .iter()
            .map(|file| {
                existing
                    .iter_mut()
                    .find(|(old, focus)| old.path == file.path && focus.is_some())
                    .and_then(|(_, focus)| focus.take())
                    .unwrap_or_else(|| cx.focus_handle().tab_stop(true))
            })
            .collect();
        self.value = value;
        self.retain_selected_bytes();
        cx.notify();
    }
}

fn describe_change(change: &FileChanged) -> Option<String> {
    if change.reason == FileChangeReason::Reset {
        return None;
    }
    let mut parts = Vec::new();
    let plural = |count| if count == 1 { "file" } else { "files" };
    let added = change.added.len();
    let rejected = change.rejected.len();
    if added != 0 {
        parts.push(format!("{added} {} accepted.", plural(added)));
    }
    if rejected != 0 {
        parts.push(format!("{rejected} {} rejected.", plural(rejected)));
    }
    if added == 0 {
        match change.removed.as_slice() {
            [] => {}
            [file] => parts.push(format!("{} removed.", file.name())),
            files => parts.push(format!("{} files removed.", files.len())),
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn is_file_paste(key: &gpui::Keystroke) -> bool {
    let modifiers = key.modifiers;
    key.key == "v"
        && (modifiers.platform || modifiers.control)
        && !modifiers.alt
        && !modifiers.shift
}

fn accept_tokens(accept: &str) -> Vec<String> {
    accept
        .split(',')
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect()
}

fn drag_rejected(paths: &[PathBuf], capacity: usize, directory: bool, tokens: &[String]) -> bool {
    capacity == 0
        || paths.len() > capacity
        || (!directory
            && !tokens.is_empty()
            && paths
                .iter()
                .any(|path| !accepts(&file_metadata(path.clone(), None, 0), tokens)))
}

fn accepts(file: &SelectedFile, tokens: &[String]) -> bool {
    let name = file.name().to_ascii_lowercase();
    let mime = file
        .mime_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    tokens.iter().any(|token| {
        if token.starts_with('.') {
            name.ends_with(token)
        } else if token == "*" || token == "*/*" {
            true
        } else if let Some(prefix) = token.strip_suffix('*') {
            prefix.ends_with('/') && mime.starts_with(prefix)
        } else {
            mime == *token
        }
    })
}

fn collect_paths(paths: Vec<PathBuf>, directory: bool) -> Vec<Result<SelectedFile, FileRejection>> {
    let mut files = Vec::new();
    for path in paths {
        let base = directory.then(|| path.parent().unwrap_or_else(|| Path::new("")).to_owned());
        let mut pending = vec![(path, true)];
        while let Some((path, root)) = pending.pop() {
            match std::fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_dir() && directory => {
                    match std::fs::read_dir(&path).and_then(|entries| {
                        entries
                            .map(|entry| entry.map(|entry| entry.path()))
                            .collect::<std::io::Result<Vec<_>>>()
                    }) {
                        Ok(mut children) => {
                            children.sort_unstable();
                            pending.extend(children.into_iter().rev().map(|path| (path, false)));
                        }
                        Err(_) => files.push(Err(inaccessible(path))),
                    }
                }
                Ok(metadata) if metadata.is_file() => {
                    files.push(Ok(file_metadata(path, base.as_deref(), metadata.len())))
                }
                Ok(metadata) if metadata.is_symlink() && root => match std::fs::metadata(&path) {
                    Ok(metadata) if metadata.is_file() => {
                        files.push(Ok(file_metadata(path, base.as_deref(), metadata.len())))
                    }
                    _ => files.push(Err(inaccessible(path))),
                },
                _ => files.push(Err(inaccessible(path))),
            }
        }
    }
    files
}

fn inaccessible(path: PathBuf) -> FileRejection {
    FileRejection {
        path,
        reasons: vec![FileRejectionReason::Other("file-unreadable".into())],
    }
}

fn file_metadata(path: PathBuf, base: Option<&Path>, size: u64) -> SelectedFile {
    let extension = path
        .extension()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime_type = match extension.as_str() {
        "pdf" => "application/pdf",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        _ => "",
    };
    let relative_path = base
        .and_then(|base| path.strip_prefix(base).ok())
        .map(Path::to_owned);
    SelectedFile {
        path,
        relative_path,
        mime_type: mime_type.into(),
        size,
    }
}

impl Focusable for FileInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FormControl for FileInput {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.set_form_disabled(disabled, cx);
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.disabled() {
            return Vec::new();
        }
        self.value
            .iter()
            .map(|file| match self.in_memory_file(file) {
                Some(file) => FormValue::FileBytes(file.clone()),
                None => FormValue::File(file.path.clone()),
            })
            .collect()
    }

    fn violations(&self) -> Vec<Violation> {
        if self.options.required && !self.disabled() && self.value.is_empty() {
            vec![Violation::new("valueMissing", "Choose a file.")]
        } else {
            Vec::new()
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.pending.take();
        self.picking = false;
        self.announcement = "".into();
        self.pending_value.clear();
        if !self.controlled || self.has_default {
            self.commit(
                self.options.default_value.clone(),
                Vec::new(),
                FileChangeReason::Reset,
                cx,
            );
        }
        self.retain_selected_bytes();
        cx.notify();
    }
}

impl Render for FileInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if let Some((focus, index)) = self.removed_item.take()
            && focus.is_focused(window)
        {
            if !self.remove_focus.contains(&focus) && !self.disabled() {
                self.focus_after_removal(index, window, cx);
            } else {
                self.removed_item = Some((focus, index));
            }
        }
        if let Some(focused) = self
            .remove_focus
            .iter()
            .find(|focus| focus.is_focused(window))
        {
            self.active_item = Some(focused.clone());
        }
        let active = self
            .active_item
            .as_ref()
            .and_then(|active| self.remove_focus.iter().position(|focus| focus == active))
            .unwrap_or(0);
        for (index, focus) in self.remove_focus.iter_mut().enumerate() {
            *focus = focus.clone().tab_stop(index == active);
        }
        let available = !self.disabled() && !self.picking;
        let focus = self.focus.clone();
        let capacity = self.remaining_capacity();
        let directory = self.options.directory;
        let accept = accept_tokens(&self.options.accept);
        div()
            .id("file-input")
            .role(Role::Group)
            .aria_label(self.label.clone())
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(available, |element| {
                element
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                        if !event.is_held
                            && is_file_paste(&event.keystroke)
                            && this.paste_from_clipboard(cx)
                        {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }))
                    .drag_over(move |style, paths: &ExternalPaths, _, _| {
                        let rejected = drag_rejected(paths.paths(), capacity, directory, &accept);
                        style.bg(rgb(if rejected {
                            palette.danger_surface
                        } else {
                            palette.track
                        }))
                    })
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                        this.load_paths(paths.paths().to_vec(), FileChangeReason::Drop, cx);
                    }))
            })
            .child(
                div()
                    .id("pick")
                    .role(Role::Button)
                    .aria_label(self.label.clone())
                    .border_1()
                    .rounded_md()
                    .p(px(8.))
                    .border_color(rgb(palette.muted))
                    .focus_visible(|style| style.border_color(rgb(palette.accent)))
                    .when(self.options.required, |element| {
                        element.aria_description("Required")
                    })
                    .when(self.disabled(), |element| {
                        element.opacity(0.5).aria_description("Unavailable")
                    })
                    .when(!self.disabled(), |element| element.track_focus(&self.focus))
                    .when(available, |element| {
                        element.cursor_pointer().on_click(cx.listener(
                            move |this, _, window, cx| {
                                focus.focus(window, cx);
                                this.pick(cx);
                            },
                        ))
                    })
                    .child(if self.picking {
                        "Selecting files…".into()
                    } else {
                        self.label.clone()
                    }),
            )
            .children(self.value.iter().enumerate().map(|(index, file)| {
                let path = file.path.clone();

                let label = format!("Remove {}", file.name());
                div()
                    .flex()
                    .gap(px(8.))
                    .items_center()
                    .child(file.name().to_owned())
                    .when(!self.disabled(), |row| {
                        row.child(
                            div()
                                .id(&self.remove_focus[index])
                                .role(Role::Button)
                                .aria_label(label)
                                .track_focus(&self.remove_focus[index])
                                .cursor_pointer()
                                .border_1()
                                .border_color(gpui::transparent_black())
                                .focus_visible(|style| style.border_color(rgb(palette.accent)))
                                .on_key_down(cx.listener({
                                    let path = path.clone();
                                    move |this, event: &gpui::KeyDownEvent, window, cx| {
                                        let modifiers = event.keystroke.modifiers;
                                        if modifiers.alt || modifiers.platform || modifiers.control
                                        {
                                            return;
                                        }
                                        match event.keystroke.key.as_str() {
                                            "left" | "up" => {
                                                if let Some(previous) = index.checked_sub(1) {
                                                    this.remove_focus[previous].focus(window, cx);
                                                }
                                            }
                                            "right" | "down" => {
                                                if let Some(next) = this.remove_focus.get(index + 1)
                                                {
                                                    next.focus(window, cx);
                                                }
                                            }
                                            "home" => {
                                                if let Some(first) = this.remove_focus.first() {
                                                    first.focus(window, cx);
                                                }
                                            }
                                            "end" => {
                                                if let Some(last) = this.remove_focus.last() {
                                                    last.focus(window, cx);
                                                }
                                            }
                                            "backspace" | "delete" => {
                                                this.remove_item(index, &path, window, cx);
                                            }
                                            _ => return,
                                        }
                                        cx.notify();
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                }))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.remove_item(index, &path, window, cx);
                                }))
                                .child("Remove"),
                        )
                    })
            }))
            .when(!self.announcement.is_empty(), |element| {
                element.child(
                    div()
                        .id("file-status")
                        .role(Role::Status)
                        .child(self.announcement.clone()),
                )
            })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "forms")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    fn file(name: &str) -> SelectedFile {
        SelectedFile {
            path: name.into(),
            relative_path: None,
            mime_type: "image/png".into(),
            size: 1,
        }
    }

    #[gpui::test]
    fn file_multiple_selection_capacity_and_reset_emit_ordered_details(cx: &mut TestAppContext) {
        let a = file("a.png");
        let b = file("b.png");
        let c = file("c.png");
        let (input, visual) = cx.add_window_view(|_, cx| {
            FileInput::new(
                "Files",
                FileInputOptions {
                    multiple: true,
                    max_files: Some(2),
                    default_value: vec![a.clone()],
                    ..Default::default()
                },
                cx,
            )
        });
        let changes = Rc::new(std::cell::RefCell::new(Vec::<FileChanged>::new()));
        let _subscription = visual.update(|_, cx| {
            let changes = changes.clone();
            cx.subscribe(&input, move |_, change: &FileChanged, _| {
                changes.borrow_mut().push(change.clone())
            })
        });
        visual.update(|_, cx| {
            input.update(cx, |input, cx| {
                assert!(!drag_rejected(
                    std::slice::from_ref(&b.path),
                    input.remaining_capacity(),
                    false,
                    &[],
                ));
                assert!(input.receive_files(vec![b.clone(), c.clone()], cx));
                assert_eq!(input.value(), [a.clone(), b.clone()]);
                assert_eq!(input.announcement, "1 file accepted. 1 file rejected.");
                assert!(drag_rejected(
                    std::slice::from_ref(&b.path),
                    input.remaining_capacity(),
                    false,
                    &[],
                ));
                assert!(input.remove(&a.path, cx));
                assert!(!input.remove(&a.path, cx));
                assert_eq!(input.announcement, "a.png removed.");
                input.reset(cx);
                assert_eq!(input.value(), std::slice::from_ref(&a));
                assert!(input.announcement.is_empty());
                assert!(input.clear(cx));
                assert!(input.value().is_empty());
            })
        });
        let changes = changes.borrow();
        assert_eq!(changes[0].added, std::slice::from_ref(&b));
        assert!(changes[0].removed.is_empty());
        assert_eq!(
            changes[0].rejected,
            [FileRejection {
                path: c.path,
                reasons: vec![FileRejectionReason::TooManyFiles],
            }]
        );
        assert_eq!(changes[2].reason, FileChangeReason::Reset);
        assert_eq!(changes[2].added, [a]);
        assert_eq!(changes[2].removed, [b]);
    }

    #[gpui::test]
    fn file_cancel_and_inherited_disabled_leave_selection_and_prompt_untouched(
        cx: &mut TestAppContext,
    ) {
        let proposed = Rc::new(std::cell::Cell::new(0));
        let (input, visual) = cx.add_window_view(|_, cx| {
            let proposed = proposed.clone();
            FileInput::new(
                "Files",
                FileInputOptions {
                    required: true,
                    ..Default::default()
                },
                cx,
            )
            .on_before_change(move |_| {
                proposed.set(proposed.get() + 1);
                false
            })
        });
        visual.update(|_, cx| {
            input.update(cx, |input, cx| {
                assert!(!input.receive_files(vec![file("a.png")], cx));
                assert!(input.value().is_empty());
                assert!(input.announcement.is_empty());
                input.set_form_disabled(true, cx);
                assert!(!input.receive_files(vec![file("a.png")], cx));
                input.pick(cx);
                assert!(!input.picking);
                assert!(input.violations().is_empty());
                input.set_form_disabled(false, cx);
                assert_eq!(input.violations()[0].code, "valueMissing");
            })
        });
        assert_eq!(proposed.get(), 1);
    }

    #[gpui::test]
    fn file_list_has_one_tab_stop_and_keeps_a_surviving_items_identity(cx: &mut TestAppContext) {
        let first = file("a.png");
        let second = file("b.png");
        let (input, visual) = cx.add_window_view(|_, cx| {
            FileInput::new(
                "Files",
                FileInputOptions {
                    default_value: vec![first.clone(), second],
                    multiple: true,
                    ..Default::default()
                },
                cx,
            )
        });
        visual.run_until_parked();
        let stable_id = visual.update(|window, cx| {
            let input = input.read(cx);
            assert!(input.remove_focus[0].tab_stop);
            assert!(!input.remove_focus[1].tab_stop);
            let focus = input.remove_focus[0].clone();
            let id = gpui::ElementId::from(&input.remove_focus[1]);
            focus.focus(window, cx);
            id
        });
        visual.simulate_keystrokes("end");
        visual.run_until_parked();
        visual.update(|window, cx| {
            input.update(cx, |input, cx| {
                assert!(input.remove_focus[1].is_focused(window));
                assert!(!input.remove_focus[0].tab_stop);
                assert!(input.remove_focus[1].tab_stop);
                assert_ne!(gpui::ElementId::from(&input.remove_focus[0]), stable_id);
                assert!(input.remove(&first.path, cx));
                assert_eq!(gpui::ElementId::from(&input.remove_focus[0]), stable_id);
            })
        });
    }
}
