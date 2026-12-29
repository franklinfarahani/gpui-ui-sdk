#![doc(alias = "file-input")]
//! Upstream `components/file-input/file-input.ts` and its native interaction helpers.
//! Compose `FileInput::new()` with a trigger, drop zone and list. GPUI uses
//! the platform path chooser instead of a browser file input.

mod agent;
pub use agent::FileInputBinding;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::{Rc, Weak},
};

use gpui::{App, ClickEvent, PathPromptOptions, Role, SharedString, Task, Window};

pub use crate::forms::files::{InMemoryFile, SelectedFile};
pub use crate::forms::{
    FileLike, FileRejection, FileRejectionReason, FileRules, format_file_size, relative_path,
};
use crate::{
    field::{Around, FieldProps},
    form::FormData,
    forms::FileAccept,
    foundation::forms::{Control, Missing, Validity},
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeSource, CommitDetails, Controller,
        EventDetails, Focusable, InputEvent, PartContext, Primitive, PrimitiveContext,
        PrimitiveInstance, PropKind, PropSchema, Scope, SlotDefinition, SlotFactory, StatePatch,
        create_change, create_controller,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
};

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

/// Why a selection changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileInputValueChangeReason {
    /// Native chooser.
    #[doc(alias = "picker")]
    Picker,
    /// Files dropped onto the window.
    #[doc(alias = "drop")]
    Drop,
    /// Files pasted from the clipboard.
    #[doc(alias = "paste")]
    Paste,
    /// The remove button or its keyboard equivalent.
    #[doc(alias = "remove-press")]
    RemovePress,
    /// The form was reset.
    #[doc(alias = "reset")]
    Reset,
    /// A direct API call.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Options for a write through the file input API.
pub type FileInputChangeOptions = ChangeOptions<FileInputValueChangeReason>;

/// The outcome of a file selection operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInputChange {
    /// Why the files changed.
    pub reason: FileInputValueChangeReason,
    /// Files that joined the selection.
    pub added: Vec<SelectedFile>,
    /// Files that left the selection.
    pub removed: Vec<SelectedFile>,
    /// Files that did not pass validation.
    pub rejected: Vec<FileRejection>,
}

/// A cancelable selection proposal.
#[derive(Clone, Debug)]
pub struct FileInputValueChangeDetails {
    /// Files that joined the selection.
    pub added: Vec<SelectedFile>,
    /// Files that left the selection.
    pub removed: Vec<SelectedFile>,
    /// Files that did not pass validation.
    pub rejected: Vec<FileRejection>,
    details: ChangeDetails<FileInputValueChangeReason, InputEvent>,
}

impl std::ops::Deref for FileInputValueChangeDetails {
    type Target = ChangeDetails<FileInputValueChangeReason, InputEvent>;
    fn deref(&self) -> &Self::Target {
        &self.details
    }
}

impl std::ops::DerefMut for FileInputValueChangeDetails {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.details
    }
}

type Validator = Rc<dyn Fn(&SelectedFile, &[SelectedFile]) -> Option<SharedString>>;
type ValueListener = Rc<dyn Fn(&[SelectedFile], &mut FileInputValueChangeDetails)>;
type RejectListener =
    Rc<dyn Fn(&[FileRejection], &CommitDetails<FileInputValueChangeReason, InputEvent>)>;
type Announcement = Rc<dyn Fn(&FileInputChange) -> Option<SharedString>>;
type Capture =
    Rc<dyn Fn(FileCapture, &mut App) -> Task<Result<Option<Vec<gpui::Image>>, SharedString>>>;

/// Options for the file input root.
#[derive(Clone, Default)]
pub struct FileInputOptions {
    /// Accepted extensions and MIME types.
    pub accept: Option<FileAccept>,
    /// Maximum accepted file count.
    #[doc(alias = "maxFiles")]
    pub max_files: Option<usize>,
    /// Maximum size in bytes.
    #[doc(alias = "maxSize")]
    pub max_size: Option<u64>,
    /// Minimum size in bytes.
    #[doc(alias = "minSize")]
    pub min_size: Option<u64>,
    /// An additional rejection check.
    pub validate: Option<Validator>,
    /// The selection supplied by a controlling app.
    pub value: Option<Vec<SelectedFile>>,
    /// Initial selection and reset value.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<Vec<SelectedFile>>,
    /// Called with the proposed selection before it is committed.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<ValueListener>,
    /// Called when files fail validation.
    #[doc(alias = "onReject")]
    pub on_reject: Option<RejectListener>,
    /// Whether files accumulate or replace the selection.
    pub multiple: bool,
    /// Enables selecting a complete directory.
    pub directory: bool,
    /// Preferred camera.
    pub capture: Option<FileCapture>,
    /// Name used when submitting files.
    pub name: Option<SharedString>,
    /// The id of an associated form.
    pub form: Option<SharedString>,
    /// Requires a file before form submission.
    pub required: bool,
    /// Disables user interaction.
    pub disabled: bool,
    /// Overrides what assistive technology hears after a change.
    pub announcement: Option<Announcement>,
    /// An external API handle.
    pub controller: Option<FileInputController>,
    /// Enables diagnostics.
    pub debug: bool,
    capture_with: Option<Capture>,
}

impl std::fmt::Debug for FileInputOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileInputOptions")
            .field("value", &self.value)
            .field("multiple", &self.multiple)
            .field("directory", &self.directory)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// What the root exposes to render functions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileInputState {
    /// Selected files.
    pub value: Vec<SelectedFile>,
    /// Whether interaction is disabled.
    pub disabled: bool,
    /// Whether the form requires a file.
    pub required: bool,
    /// Whether a drop zone is active.
    pub dragging: bool,
}

/// Which part of the window accepts drops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileInputDropzoneTarget {
    /// The drop zone's bounds.
    #[default]
    #[doc(alias = "element")]
    Element,
    /// Anywhere in the window.
    #[doc(alias = "document")]
    Document,
}

/// Additional native focus target for pasted files.
#[derive(Clone, Debug)]
pub enum FileInputPasteTarget {
    /// Anywhere in the window.
    Document,
    /// The native focus handle of another control.
    Element(gpui::FocusHandle),
}

/// Drop zone props.
#[derive(Clone, Debug, Default)]
pub struct FileInputDropzoneProps {
    /// Where native files can be dropped.
    pub target: FileInputDropzoneTarget,
    /// Where file pastes can originate.
    #[doc(alias = "pasteTarget")]
    pub paste_target: Option<FileInputPasteTarget>,
}

/// State of a drop zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileInputDropzoneState {
    /// Whether files are being dragged over the drop target.
    pub dragging: bool,
    /// Whether the drag appears to contain acceptable files.
    #[doc(alias = "dragAccept")]
    pub drag_accept: bool,
    /// Whether the drag appears to be unacceptable.
    #[doc(alias = "dragReject")]
    pub drag_reject: bool,
    /// Whether interaction is disabled.
    pub disabled: bool,
}

/// Which file an item represents.
#[derive(Clone, Debug, Default)]
pub struct FileInputItemProps {
    /// The file to show.
    pub file: Option<SelectedFile>,
    /// A key supplied by the renderer.
    pub value: Option<SharedString>,
}

/// Remove button props. If left empty, the parent item supplies its file.
pub type FileInputItemRemoveProps = FileInputItemProps;

/// Selection state of a list entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInputItemState {
    /// The rendered file.
    pub file: Option<SelectedFile>,
    /// The file's zero-based position, when it is selected.
    pub index: Option<usize>,
    /// Whether interaction is disabled.
    pub disabled: bool,
}

/// State of a remove button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileInputItemRemoveState {
    /// Whether removal is disabled.
    pub disabled: bool,
}

/// State of the list.
pub type FileInputListState = FileInputState;
/// State of the picker trigger.
pub type FileInputTriggerState = FileInputState;

/// Connects a trigger to a file input outside its root.
#[derive(Clone, Debug, Default)]
pub struct FileInputTriggerProps {
    /// The controller that owns the trigger.
    pub controller: Option<FileInputController>,
}

/// Persistent file input state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileInputStore {
    public: FileInputState,
    initial: Vec<SelectedFile>,
    drags: HashMap<SharedString, bool>,
    active: Option<SharedString>,
}

/// File input API.
#[derive(Debug)]
pub struct FileInputApi {
    context: PrimitiveContext<Self>,
    value: Change<FileInputStore, &'static str, Vec<SelectedFile>>,
    own: RefCell<Weak<PrimitiveInstance<Self>>>,
    pending: RefCell<Option<Task<()>>>,
    load_generation: Cell<u64>,
    document_paths: RefCell<HashMap<SharedString, Vec<PathBuf>>>,
    memory: RefCell<HashMap<PathBuf, InMemoryFile>>,
    pending_memory: RefCell<Vec<PathBuf>>,
    field: RefCell<FieldProps>,
    window: Cell<Option<gpui::AnyWindowHandle>>,
}

/// Core file input definition.
pub type FileInputPrimitive = FileInputApi;

/// A handle for reading and changing an attached file input.
#[derive(Clone, Debug, Default)]
pub struct FileInputController(Controller<FileInputApi>);

/// Creates a file input controller.
#[must_use]
#[doc(alias = "createFileInputController")]
pub fn create_file_input_controller() -> FileInputController {
    FileInputController(create_controller())
}

impl FileInputController {
    /// Reads the selected files, when attached.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<Vec<SelectedFile>> {
        self.0.instance().map(|i| i.get_value())
    }
    /// Replaces all files without running validation.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        files: Vec<SelectedFile>,
        how: FileInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setValue")
            .is_some_and(|i| i.set_value(files, how, cx))
    }
    /// Adds accepted files to the selection.
    #[doc(alias = "addFiles")]
    pub fn add_files(
        &self,
        files: Vec<SelectedFile>,
        how: FileInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("addFiles")
            .is_some_and(|i| i.add_files(files, how, cx))
    }
    /// Removes one file.
    #[doc(alias = "removeFile")]
    pub fn remove_file(
        &self,
        file: &SelectedFile,
        how: FileInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("removeFile")
            .is_some_and(|i| i.remove_file(file, how, cx))
    }
    /// Removes every file.
    pub fn clear(&self, how: FileInputChangeOptions, cx: &mut App) -> bool {
        self.0.for_action("clear").is_some_and(|i| i.clear(how, cx))
    }
    /// Opens the native file picker.
    pub fn open(&self, cx: &mut App) -> bool {
        self.0.for_action("open").is_some_and(|i| i.open(cx))
    }
    /// Focuses the trigger, if attached.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(i) = self.0.for_action("focus") {
            i.focus(window, cx);
        }
    }
    /// Whether files are over a drop zone.
    #[must_use]
    #[doc(alias = "isDragging")]
    pub fn is_dragging(&self) -> bool {
        self.0.instance().is_some_and(|i| i.is_dragging())
    }
}

impl FileInputApi {
    /// The file input's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        use PropKind::{Boolean, Callback, Number, String, Value};
        PropSchema::default()
            .with("accept", String)
            .with("maxFiles", Number)
            .with("maxSize", Number)
            .with("minSize", Number)
            .with("validate", Value)
            .with("value", Value)
            .with("defaultValue", Value)
            .with("onValueChange", Callback)
            .with("onReject", Callback)
            .with("multiple", Boolean)
            .with("directory", Boolean)
            .with("capture", Value)
            .with("name", String)
            .with("form", String)
            .with("required", Boolean)
            .with("disabled", Boolean)
            .with("announcement", Value)
            .with("controller", Value)
    }

    /// The file input's part definitions.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(ControlPart::slot())
            .slot(TriggerPart::slot())
            .slot(DropzonePart::slot())
            .slot(ListPart::slot())
            .slot(ItemPart::slot())
            .slot(RemovePart::slot())
    }

    /// Returns the current selection.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<SelectedFile> {
        self.value.get()
    }

    /// Replaces the selection without validation.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Vec<SelectedFile>,
        how: FileInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.commit(value, Vec::new(), how, cx)
    }

    /// Validates and adds files.
    #[doc(alias = "addFiles")]
    pub fn add_files(
        &self,
        files: Vec<SelectedFile>,
        how: FileInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.receive(files.into_iter().map(Ok), how, cx)
    }

    /// Removes one file.
    #[doc(alias = "removeFile")]
    pub fn remove_file(
        &self,
        file: &SelectedFile,
        how: FileInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        if self.disabled() {
            return false;
        }
        let mut value = self.get_value();
        let Some(index) = value.iter().position(|item| item == file) else {
            return false;
        };
        value.remove(index);
        self.set_value(value, how, cx)
    }

    /// Removes every file.
    pub fn clear(&self, how: FileInputChangeOptions, cx: &mut App) -> bool {
        self.set_value(Vec::new(), how, cx)
    }

    /// Opens the native chooser.
    pub fn open(&self, cx: &mut App) -> bool {
        if self.disabled() || self.pending.borrow().is_some() {
            return false;
        }
        let opts = self.context.options();
        let generation = self.begin_load();
        let weak = self.own.borrow().clone();
        if !opts.directory
            && let (Some(camera), Some(capture)) = (opts.capture, &opts.capture_with)
        {
            let task = capture(camera, cx);
            self.pending.replace(Some(cx.spawn(async move |cx| {
                let result = task.await;
                cx.update(|cx| {
                    if let Some(i) = weak.upgrade() {
                        i.pending.take();
                        if i.load_generation.get() == generation
                            && let Ok(Some(images)) = result
                        {
                            i.receive_images(images, FileInputValueChangeReason::Picker, cx);
                        }
                    }
                });
            })));
            return true;
        }
        let directory = opts.directory;
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: !directory,
            directories: directory,
            multiple: opts.multiple || directory,
            prompt: None,
        });
        self.pending.replace(Some(cx.spawn(async move |cx| {
            let result = match prompt.await {
                Ok(Ok(Some(paths))) => Some(
                    cx.background_executor()
                        .spawn(async move { crate::forms::collect_paths(paths, directory, false) })
                        .await,
                ),
                _ => None,
            };
            cx.update(|cx| {
                if let Some(i) = weak.upgrade() {
                    i.pending.take();
                    if i.load_generation.get() == generation
                        && let Some(files) = result
                    {
                        i.receive(files, why(FileInputValueChangeReason::Picker), cx);
                    }
                }
            });
        })));
        true
    }

    /// Focuses the picker trigger.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if !self.disabled()
            && let Some(trigger) = self.context.parts().all("trigger").first()
        {
            trigger.focus().focus(window, cx);
        }
    }

    /// Whether a file drag is active.
    #[must_use]
    #[doc(alias = "isDragging")]
    pub fn is_dragging(&self) -> bool {
        !self.context.store().get().drags.is_empty()
    }

    /// Gets the bytes for a selection created from a clipboard image or camera.
    #[must_use]
    pub fn in_memory_file(&self, file: &SelectedFile) -> Option<InMemoryFile> {
        self.memory.borrow().get(&file.path).cloned()
    }

    fn disabled(&self) -> bool {
        self.context.options().disabled || self.field.borrow().disabled
    }

    fn root_state(&self, s: &FileInputStore) -> FileInputState {
        FileInputState {
            disabled: self.disabled(),
            dragging: !s.drags.is_empty(),
            ..s.public.clone()
        }
    }

    fn receive(
        &self,
        files: impl IntoIterator<Item = Result<SelectedFile, FileRejection>>,
        how: FileInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        if self.disabled() {
            return false;
        }
        let options = self.context.options();
        let multiple = options.multiple || options.directory;
        let current = self.get_value();
        let validator = options.validate.clone();
        let rules = FileRules {
            accept: options.accept.clone(),
            multiple: Some(multiple),
            max_files: options.max_files.map(|max| {
                if multiple {
                    max.saturating_sub(current.len())
                } else {
                    max
                }
            }),
            max_size: options.max_size,
            min_size: options.min_size,
            validate: validator.map(|validate| {
                Box::new(move |file: &SelectedFile, accepted: &[SelectedFile]| {
                    validate(file, accepted)
                }) as _
            }),
        };
        let (mut accepted, rejected) = rules.validate_candidates(files);
        if multiple {
            let mut seen = current
                .iter()
                .map(|file| file.path.clone())
                .collect::<std::collections::HashSet<_>>();
            accepted.retain(|file| seen.insert(file.path.clone()));
        }
        let mut value = if multiple || accepted.is_empty() {
            current
        } else {
            Vec::new()
        };
        value.extend(accepted);
        self.commit(value, rejected, how, cx)
    }

    fn commit(
        &self,
        value: Vec<SelectedFile>,
        rejected: Vec<FileRejection>,
        how: FileInputChangeOptions,
        cx: &mut App,
    ) -> bool {
        let old = self.get_value();
        let reason = how.reason.unwrap_or(FileInputValueChangeReason::Imperative);
        let cause = crate::kernel::Cause::current();
        let source = how.event.as_ref().map_or_else(
            || {
                cause
                    .acting_for
                    .or(cause.source)
                    .unwrap_or(ChangeSource::Programmatic)
            },
            InputEvent::source,
        );
        let interaction = EventDetails {
            reason,
            event: how.event,
            source,
        };
        let options = self.context.options();
        let change = FileInputChange {
            reason,
            added: file_difference(&value, &old),
            removed: file_difference(&old, &value),
            rejected,
        };
        let changed = old != value;
        let accepted = self
            .value
            .request(value, interaction.clone(), |files, details| {
                if let Some(callback) = &options.on_value_change {
                    let mut payload = FileInputValueChangeDetails {
                        details: details.clone(),
                        added: change.added.clone(),
                        removed: change.removed.clone(),
                        rejected: change.rejected.clone(),
                    };
                    callback(files, &mut payload);
                    if payload.canceled() {
                        details.cancel();
                    }
                }
            });
        if !change.rejected.is_empty()
            && let Some(callback) = &options.on_reject
        {
            callback(&change.rejected, &interaction);
        }
        if changed && !accepted {
            return false;
        }
        if changed {
            if !options.multiple && !options.directory {
                self.invalidate_loads();
            }
            if options.value.is_some() {
                // Only the latest accepted proposal can still be delivered.
                let memory = self.memory.borrow();
                self.pending_memory.replace(
                    change
                        .added
                        .iter()
                        .filter(|file| memory.contains_key(&file.path))
                        .map(|file| file.path.clone())
                        .collect(),
                );
            } else {
                self.reconcile_active();
            }
            self.prune_memory();
        }
        let message = match &options.announcement {
            Some(announce) => announce(&change),
            None => summarize(&change),
        };
        if let Some(message) = message {
            crate::platform::announce(
                message,
                crate::platform::AnnounceOptions {
                    window: self.window.get(),
                    ..Default::default()
                },
                cx,
            );
        }
        accepted
    }

    fn reconcile_active(&self) {
        let state = self.context.store().get();
        let Some(key) = state.active else { return };
        let active_exists = self
            .context
            .parts()
            .get("item", key.as_ref())
            .is_some_and(|item| {
                item.props::<FileInputItemProps>()
                    .and_then(|props| props.file.clone())
                    .is_some_and(|file| state.public.value.contains(&file))
            });
        if !active_exists {
            self.context
                .store()
                .update(vec!["active"], false, |s| s.active = None);
        }
    }

    fn prune_memory(&self) {
        if self.memory.borrow().is_empty() {
            return;
        }
        let state = self.context.store().get();
        let pending = self.pending_memory.borrow();
        self.memory.borrow_mut().retain(|path, _| {
            state
                .initial
                .iter()
                .chain(&state.public.value)
                .any(|file| &file.path == path)
                || pending.contains(path)
        });
    }

    fn invalidate_loads(&self) {
        self.load_generation
            .set(self.load_generation.get().wrapping_add(1));
    }

    fn begin_load(&self) -> u64 {
        let options = self.context.options();
        if !options.multiple && !options.directory {
            self.invalidate_loads();
        }
        self.load_generation.get()
    }

    fn load_paths(&self, paths: Vec<PathBuf>, reason: FileInputValueChangeReason, cx: &mut App) {
        if self.disabled() || paths.is_empty() {
            return;
        }
        let directory = self.context.options().directory;
        let generation = self.begin_load();
        let weak = self.own.borrow().clone();
        let dropped = reason == FileInputValueChangeReason::Drop;
        cx.spawn(async move |cx| {
            let batch = cx
                .background_executor()
                .spawn(async move { crate::forms::collect_paths(paths, directory, dropped) })
                .await;
            cx.update(|cx| {
                if let Some(i) = weak.upgrade()
                    && i.load_generation.get() == generation
                {
                    i.receive(batch, why(reason), cx);
                }
            });
        })
        .detach();
    }

    fn receive_images(
        &self,
        images: Vec<gpui::Image>,
        reason: FileInputValueChangeReason,
        cx: &mut App,
    ) {
        self.receive_with_memory(
            images.into_iter().map(|image| {
                let (file, bytes) = crate::forms::in_memory_image(image);
                Ok((file, Some(bytes)))
            }),
            reason,
            cx,
        );
    }

    fn receive_with_memory(
        &self,
        files: impl IntoIterator<Item = FileCandidate>,
        reason: FileInputValueChangeReason,
        cx: &mut App,
    ) {
        let files = files.into_iter().map(|result| {
            result.map(|(file, bytes)| {
                if let Some(bytes) = bytes {
                    self.memory.borrow_mut().insert(file.path.clone(), bytes);
                }
                file
            })
        });
        self.receive(files, why(reason), cx);
        self.prune_memory();
    }

    fn paste(&self, cx: &mut App) -> bool {
        if self.disabled() {
            return false;
        }
        let Some(item) = cx.read_from_clipboard() else {
            return false;
        };
        use gpui::ClipboardEntry::{ExternalPaths, Image, String as Text};
        // GPUI supplies typed file/image data and plain text without browser HTML
        // wrappers. Preserve ordinary text as text, but allow the source URL a
        // copied image can carry alongside its bytes.
        let image_is_file = item.entries.iter().all(|entry| match entry {
            Text(text) => {
                let text = text.text.trim();
                text.is_empty() || clipboard_image_url(text)
            }
            _ => true,
        });
        let entries: Vec<_> = item
            .entries
            .into_iter()
            .filter(|entry| match entry {
                ExternalPaths(paths) => !paths.paths().is_empty(),
                Image(_) => image_is_file,
                Text(_) => false,
            })
            .collect();
        if entries.is_empty() {
            return false;
        }
        if entries.iter().all(|entry| matches!(entry, Image(_))) {
            self.receive_images(
                entries
                    .into_iter()
                    .filter_map(|entry| match entry {
                        Image(image) => Some(image),
                        _ => None,
                    })
                    .collect(),
                FileInputValueChangeReason::Paste,
                cx,
            );
            return true;
        }

        let directory = self.context.options().directory;
        let generation = self.begin_load();
        let weak = self.own.borrow().clone();
        cx.spawn(async move |cx| {
            let files = cx
                .background_executor()
                .spawn(async move {
                    let mut files = Vec::new();
                    for entry in entries {
                        match entry {
                            ExternalPaths(paths) => files.extend(
                                crate::forms::collect_paths(
                                    paths.paths().to_vec(),
                                    directory,
                                    false,
                                )
                                .into_iter()
                                .map(|file| file.map(|file| (file, None))),
                            ),
                            Image(image) => {
                                let (file, bytes) = crate::forms::in_memory_image(image);
                                files.push(Ok((file, Some(bytes))));
                            }
                            Text(_) => {}
                        }
                    }
                    files
                })
                .await;
            cx.update(|cx| {
                if let Some(instance) = weak.upgrade()
                    && instance.load_generation.get() == generation
                {
                    instance.receive_with_memory(files, FileInputValueChangeReason::Paste, cx);
                }
            });
        })
        .detach();
        true
    }
}

type FileCandidate = Result<(SelectedFile, Option<InMemoryFile>), FileRejection>;

fn clipboard_image_url(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, value)| {
        scheme
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
            && scheme
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-'))
            && !value.is_empty()
            && !value.chars().any(char::is_whitespace)
    })
}

fn file_difference(files: &[SelectedFile], excluded: &[SelectedFile]) -> Vec<SelectedFile> {
    let mut remaining: Vec<_> = excluded.iter().collect();
    files
        .iter()
        .filter(|file| {
            let Some(index) = remaining.iter().position(|other| other == file) else {
                return true;
            };
            remaining.swap_remove(index);
            false
        })
        .cloned()
        .collect()
}

fn summarize(change: &FileInputChange) -> Option<SharedString> {
    if change.added.is_empty() && change.rejected.is_empty() {
        return match change.removed.as_slice() {
            [] => None,
            [file] => Some(format!("{} removed.", file.name()).into()),
            _ => Some(format!("{} files removed.", change.removed.len()).into()),
        };
    }
    let mut parts = Vec::new();
    for (count, verb) in [
        (change.added.len(), "accepted"),
        (change.rejected.len(), "rejected"),
    ] {
        if count > 0 {
            let noun = if count == 1 { "file" } else { "files" };
            parts.push(format!("{count} {noun} {verb}."));
        }
    }
    Some(parts.join(" ").into())
}

fn why(reason: FileInputValueChangeReason) -> FileInputChangeOptions {
    FileInputChangeOptions {
        reason: Some(reason),
        event: None,
    }
}

impl Primitive for FileInputApi {
    const NAME: &'static str = "file-input";
    type Options = FileInputOptions;
    type State = FileInputStore;
    type Key = &'static str;

    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &FileInputOptions) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|c| c.0.clone())
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
    }

    fn state(o: &FileInputOptions) -> FileInputStore {
        let value = o
            .value
            .clone()
            .or_else(|| o.default_value.clone())
            .unwrap_or_default();
        FileInputStore {
            initial: o.default_value.clone().unwrap_or_else(|| value.clone()),
            public: FileInputState {
                value,
                required: o.required,
                disabled: o.disabled,
                dragging: false,
            },
            ..FileInputStore::default()
        }
    }
    fn project(o: &FileInputOptions, _: &FileInputStore) -> StatePatch<FileInputStore, Self::Key> {
        let mut p = StatePatch::default();
        p.set(
            "required",
            |s: &mut FileInputStore| &mut s.public.required,
            o.required,
        );
        p.set(
            "disabled",
            |s: &mut FileInputStore| &mut s.public.disabled,
            o.disabled,
        );
        if let Some(value) = &o.value {
            p.set("value", |s| &mut s.public.value, value.clone());
        }
        if let Some(initial) = &o.default_value {
            p.set("initial", |s| &mut s.initial, initial.clone());
        }
        p
    }
    fn setup(c: &PrimitiveContext<Self>) -> Self {
        let value = create_change(
            c.store().clone(),
            "value",
            |s| &s.public.value,
            |s, files| s.public.value = files,
        );
        value.sync(c.options().value.clone());
        Self {
            context: c.clone(),
            value,
            own: RefCell::default(),
            pending: RefCell::default(),
            load_generation: Cell::default(),
            document_paths: RefCell::default(),
            memory: RefCell::default(),
            pending_memory: RefCell::default(),
            field: RefCell::default(),
            window: Cell::default(),
        }
    }
    fn sync(&self, previous: &FileInputOptions, c: &PrimitiveContext<Self>) {
        let options = c.options();
        self.value.sync(options.value.clone());
        if options.disabled && !previous.disabled {
            self.invalidate_loads();
        }
        if previous.value != options.value {
            self.reconcile_active();
            self.pending_memory.borrow_mut().clear();
            if !options.multiple && !options.directory {
                self.invalidate_loads();
            }
        }
        self.prune_memory();
    }
}

impl PartSpec for FileInputApi {
    type Primitive = Self;
    type State = FileInputState;
    type Props = ();
    fn slot() -> SlotDefinition<Self, (), FileInputState> {
        SlotDefinition::<Self, (), _>::new("root", |s, p| p.instance.root_state(s))
    }
}

impl RootPart for FileInputApi {
    fn rendered(
        instance: &Rc<PrimitiveInstance<Self>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        instance.own.replace(Rc::downgrade(instance));
        instance.window.set(Some(window.window_handle()));
        let around = Around::find(scope, instance.options().form.as_ref(), None);
        let field = around.props();
        let disabled = field.disabled;
        let previous = instance.field.replace(field);
        if disabled && !previous.disabled {
            instance.invalidate_loads();
        }
        if !cx.has_active_drag() {
            instance.document_paths.borrow_mut().clear();
            instance
                .store()
                .update(vec!["drag"], false, |s| s.drags.clear());
        }
        around.join(instance.clone());
    }
}

impl Control for PrimitiveInstance<FileInputApi> {
    fn part(&self) -> Option<Rc<crate::kernel::PartHandle>> {
        self.context().parts().all("trigger").into_iter().next()
    }
    fn disabled(&self) -> bool {
        self.api().disabled()
    }
    fn required(&self) -> bool {
        self.options().required
    }
    fn validity(&self) -> Validity {
        if self.required() && self.api().get_value().is_empty() {
            Validity::missing(Missing::Select)
        } else {
            Validity::default()
        }
    }
    fn entries(&self, data: &mut FormData) {
        if let Some(name) = self
            .options()
            .name
            .clone()
            .or_else(|| self.field.borrow().name.clone())
        {
            for file in self.api().get_value() {
                let memory = self.api().in_memory_file(&file);
                data.append_file(name.clone(), file, memory);
            }
        }
    }
    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(window, cx);
    }
    fn is_focused(&self, window: &Window, _: &App) -> bool {
        self.part().is_some_and(|p| p.focus().is_focused(window))
    }
    fn bounds(&self) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.part()?.bounds()
    }
    fn reset(&self, _: &mut Window, cx: &mut App) {
        self.pending.take();
        self.invalidate_loads();
        self.pending_memory.borrow_mut().clear();
        self.prune_memory();
        let options = self.options();
        if options.value.is_none() || options.default_value.is_some() {
            self.set_value(
                self.get().initial,
                why(FileInputValueChangeReason::Reset),
                cx,
            );
        }
    }
}

/// The file input root.
pub type FileInput = Root<FileInputApi>;

macro_rules! option {
    ($(#[$attr:meta])* $name:ident, $kind:ty, $description:literal) => {
        $(#[$attr])*
        #[doc = $description]
        #[must_use]
        pub fn $name(self, value: $kind) -> Self {
            self.set(|o| o.$name = Some(value))
        }
    };
}

macro_rules! flag {
    ($name:ident, $description:literal) => {
        #[doc = $description]
        #[must_use]
        pub fn $name(self, value: bool) -> Self {
            self.set(|o| o.$name = value)
        }
    };
}

impl FileInput {
    /// Creates a file input.
    #[must_use]
    #[track_caller]
    #[expect(
        clippy::new_without_default,
        reason = "the caller identifies the root or its part"
    )]
    pub fn new() -> Self {
        Self::make(FileInputOptions::default())
    }

    /// Options used for native picker and selection behavior.
    #[must_use]
    #[track_caller]
    pub fn with_options(options: FileInputOptions) -> Self {
        Self::make(options)
    }

    /// Sets accepted extensions and media types.
    #[must_use]
    pub fn accept(self, value: impl Into<FileAccept>) -> Self {
        self.set(|o| o.accept = Some(value.into()))
    }

    option!(
        #[doc(alias = "maxFiles")]
        max_files,
        usize,
        "Limits the file count."
    );
    option!(
        #[doc(alias = "maxSize")]
        max_size,
        u64,
        "Limits the maximum file size in bytes."
    );
    option!(
        #[doc(alias = "minSize")]
        min_size,
        u64,
        "Limits the minimum file size in bytes."
    );
    option!(value, Vec<SelectedFile>, "Sets the controlled selection.");
    option!(
        #[doc(alias = "defaultValue")]
        default_value,
        Vec<SelectedFile>,
        "Sets the reset selection."
    );
    option!(
        controller,
        FileInputController,
        "Attaches the external handle."
    );
    option!(capture, FileCapture, "Chooses the preferred camera.");
    flag!(multiple, "Accepts multiple files.");
    flag!(directory, "Selects directories.");
    flag!(required, "Requires a file before submitting.");
    flag!(disabled, "Disables user interaction.");
    flag!(debug, "Enables diagnostics.");

    /// Sets the form field name.
    #[must_use]
    pub fn name(self, name: impl Into<SharedString>) -> Self {
        self.set(|o| o.name = Some(name.into()))
    }

    /// Sets the form id.
    #[must_use]
    pub fn form(self, form: impl Into<SharedString>) -> Self {
        self.set(|o| o.form = Some(form.into()))
    }

    /// Runs an additional validation rule on each candidate.
    #[must_use]
    pub fn validate(
        self,
        run: impl Fn(&SelectedFile, &[SelectedFile]) -> Option<SharedString> + 'static,
    ) -> Self {
        self.set(|o| o.validate = Some(Rc::new(run)))
    }
    /// Listens to selection proposals.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        run: impl Fn(&[SelectedFile], &mut FileInputValueChangeDetails) + 'static,
    ) -> Self {
        self.set(|o| o.on_value_change = Some(Rc::new(run)))
    }
    /// Listens to rejected files.
    #[must_use]
    #[doc(alias = "onReject")]
    pub fn on_reject(
        self,
        run: impl Fn(&[FileRejection], &CommitDetails<FileInputValueChangeReason, InputEvent>) + 'static,
    ) -> Self {
        self.set(|o| o.on_reject = Some(Rc::new(run)))
    }
    /// Overrides or suppresses the selection announcement.
    #[must_use]
    pub fn announcement(
        self,
        run: impl Fn(&FileInputChange) -> Option<SharedString> + 'static,
    ) -> Self {
        self.set(|o| o.announcement = Some(Rc::new(run)))
    }
    /// Supplies the host's camera adapter.
    #[must_use]
    pub fn capture_with(
        self,
        run: impl Fn(FileCapture, &mut App) -> Task<Result<Option<Vec<gpui::Image>>, SharedString>>
        + 'static,
    ) -> Self {
        self.set(|o| o.capture_with = Some(Rc::new(run)))
    }
}

/// Definition for the native file control slot.
#[derive(Debug)]
pub struct ControlPart;
impl PartSpec for ControlPart {
    type Primitive = FileInputApi;
    type Props = ();
    type State = ();
    fn slot() -> SlotDefinition<FileInputApi, (), ()> {
        SlotDefinition::<FileInputApi, (), ()>::new("input", |_, _| ()).present(|_, _| false)
    }
}
/// A marker for the platform's implicit file control.
pub type FileInputControl = PartElement<ControlPart>;

/// Definition of the picker trigger.
#[derive(Debug)]
pub struct TriggerPart;
impl PartSpec for TriggerPart {
    type Primitive = FileInputApi;
    type Props = FileInputTriggerProps;
    type State = FileInputState;
    fn slot() -> SlotDefinition<FileInputApi, Self::Props, Self::State> {
        SlotDefinition::<FileInputApi, Self::Props, _>::new("trigger", |s, p| {
            p.instance.root_state(s)
        })
        .role(Role::Button)
        .attrs(|_, p| Attrs {
            disabled: p.instance.disabled(),
            ..Attrs::default()
        })
        .focusable(|_, p| {
            if p.instance.disabled() {
                Focusable::No
            } else {
                Focusable::Tab
            }
        })
        .press(|p, _, _, cx| {
            p.instance.open(cx);
        })
    }
    fn controller(props: &Self::Props) -> Option<&Controller<FileInputApi>> {
        props.controller.as_ref().map(|c| &c.0)
    }
}
/// A picker trigger.
pub type FileInputTrigger = PartElement<TriggerPart>;

/// Definition of a file drop zone.
#[derive(Debug)]
pub struct DropzonePart;
impl PartSpec for DropzonePart {
    type Primitive = FileInputApi;
    type Props = FileInputDropzoneProps;
    type State = FileInputDropzoneState;
    fn slot() -> SlotDefinition<FileInputApi, Self::Props, Self::State> {
        SlotDefinition::<FileInputApi, Self::Props, _>::new("dropzone", |s, p| {
            let drag = s.drags.get(p.handle.key()).copied();
            FileInputDropzoneState {
                dragging: drag.is_some(),
                drag_accept: drag == Some(true),
                drag_reject: drag == Some(false),
                disabled: p.instance.disabled(),
            }
        })
        .props(
            PropSchema::default()
                .with("target", PropKind::String)
                .with("pasteTarget", PropKind::Value),
        )
        .on_key_down(|p, event, window, cx| {
            let key = &event.keystroke;
            if key.key == "v"
                && (key.modifiers.platform || key.modifiers.control)
                && p.instance.paste(cx)
            {
                window.prevent_default();
                cx.stop_propagation();
            }
        })
        .bind_native(|p, window, cx| {
            let instance = Rc::downgrade(&p.instance);
            let handle = p.handle.clone();
            let target_window = window.window_handle();
            let keys = cx.intercept_keystrokes(move |event, window, cx| {
                if window.window_handle() != target_window
                    || event.keystroke.key != "v"
                    || !(event.keystroke.modifiers.platform || event.keystroke.modifiers.control)
                {
                    return;
                }
                let target = handle
                    .props::<FileInputDropzoneProps>()
                    .and_then(|p| p.paste_target.clone());
                let applies = match target {
                    Some(FileInputPasteTarget::Document) => true,
                    Some(FileInputPasteTarget::Element(focus)) => {
                        focus.contains_focused(window, cx)
                    }
                    None => false,
                };
                if applies && instance.upgrade().is_some_and(|i| i.paste(cx)) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            });
            let store = p.instance.store().clone();
            let key = p.handle.key().clone();
            crate::kernel::Subscription::new(move || {
                drop(keys);
                store.update(vec!["drag"], false, |s| {
                    s.drags.remove(&key);
                });
            })
        })
        .external_files(|p, paths, window, cx| {
            let id = window.window_handle().window_id();
            schedule_drop(cx, id, |drop| drop.claimed = true);
            clear_drag(p);
            if p.instance.disabled() {
                return;
            }
            p.instance
                .load_paths(paths.paths().to_vec(), FileInputValueChangeReason::Drop, cx);
        })
        .on_mouse_up_out(|p, _, window, cx| {
            if p.props.target != FileInputDropzoneTarget::Document
                || p.instance.disabled()
                || !cx.has_active_drag()
            {
                return;
            }
            let Some(paths) = p
                .instance
                .document_paths
                .borrow_mut()
                .remove(p.handle.key())
            else {
                return;
            };
            clear_drag(p);
            let id = window.window_handle().window_id();
            schedule_drop(cx, id, |drop| {
                let weak = Rc::downgrade(&p.instance);
                drop.fallback.get_or_insert((weak, paths));
            });
        })
        .external_exit(clear_drag)
        .external_drag(|p, e, _, cx| {
            let options = p.instance.options();
            let document = p.props.target == FileInputDropzoneTarget::Document;
            let inside = document
                || p.handle
                    .bounds()
                    .is_some_and(|b| b.contains(&e.event.position));
            let paths = e.drag(cx).paths();
            if !inside || p.instance.disabled() || paths.is_empty() {
                clear_drag(p);
                return;
            }
            let capacity = options.max_files.unwrap_or(usize::MAX);
            let capacity = if options.multiple || options.directory {
                capacity.saturating_sub(p.instance.get_value().len())
            } else {
                capacity.min(1)
            };
            let accepted = paths.len() <= capacity
                && (options.directory
                    || crate::forms::drag_paths_match(paths, options.accept.as_ref()));
            if document {
                p.instance
                    .document_paths
                    .borrow_mut()
                    .insert(p.handle.key().clone(), paths.to_vec());
            }
            p.instance.store().update(vec!["drag"], false, |s| {
                s.drags.insert(p.handle.key().clone(), accepted);
            });
        })
    }
}
fn clear_drag(p: &PartContext<FileInputApi, FileInputDropzoneProps>) {
    p.instance
        .document_paths
        .borrow_mut()
        .remove(p.handle.key());
    p.instance.store().update(vec!["drag"], false, |s| {
        s.drags.remove(p.handle.key());
    });
}

// The mouse-up outside a document zone runs in capture. Let GPUI dispatch the
// normal hovered target first, then consume the document fallback if unclaimed.
#[derive(Default)]
struct DocumentDrop {
    claimed: bool,
    fallback: Option<(Weak<PrimitiveInstance<FileInputApi>>, Vec<PathBuf>)>,
}

#[derive(Default)]
struct NativeDrops(HashMap<gpui::WindowId, DocumentDrop>);
impl gpui::Global for NativeDrops {}

fn schedule_drop(cx: &mut App, id: gpui::WindowId, update: impl FnOnce(&mut DocumentDrop)) {
    let by_window = &mut cx.default_global::<NativeDrops>().0;
    let first = !by_window.contains_key(&id);
    update(by_window.entry(id).or_default());
    if first {
        cx.defer(move |cx| {
            let drop = cx.default_global::<NativeDrops>().0.remove(&id);
            if let Some(DocumentDrop {
                claimed: false,
                fallback: Some((weak, paths)),
            }) = drop
                && let Some(instance) = weak.upgrade()
            {
                instance.load_paths(paths, FileInputValueChangeReason::Drop, cx);
            }
        });
    }
}

/// A zone that accepts pasted or dropped files.
pub type FileInputDropzone = PartElement<DropzonePart>;

impl FileInputDropzone {
    /// Sets where drops are accepted.
    #[must_use]
    pub fn target(self, target: FileInputDropzoneTarget) -> Self {
        self.map_props(|p| p.target = target)
    }
    /// Sets an additional focus scope for file pastes.
    #[must_use]
    #[doc(alias = "pasteTarget")]
    pub fn paste_target(self, target: FileInputPasteTarget) -> Self {
        self.map_props(|p| p.paste_target = Some(target))
    }
}

/// Definition of the selected files list.
#[derive(Debug)]
pub struct ListPart;
impl PartSpec for ListPart {
    type Primitive = FileInputApi;
    type Props = ();
    type State = FileInputState;
    fn slot() -> SlotDefinition<FileInputApi, (), FileInputState> {
        SlotDefinition::<FileInputApi, (), _>::new("list", |s, p| p.instance.root_state(s))
            .role(Role::List)
    }
}
/// The list of selected files.
pub type FileInputList = PartElement<ListPart>;

macro_rules! new_part {
    ($view:ident, $props:expr) => {
        impl $view {
            /// Creates this file input part.
            #[must_use]
            #[expect(
                clippy::new_without_default,
                reason = "the caller identifies the root or its part"
            )]
            pub fn new() -> Self {
                Self::with_props($props)
            }
        }
    };
}

new_part!(FileInputControl, ());
new_part!(FileInputTrigger, FileInputTriggerProps::default());
new_part!(FileInputDropzone, FileInputDropzoneProps::default());
new_part!(FileInputList, ());
new_part!(FileInputItem, FileInputItemProps::default());
new_part!(FileInputItemRemove, FileInputItemRemoveProps::default());

impl FileInputTrigger {
    /// Connects a native picker trigger outside its root.
    #[must_use]
    pub fn controller(self, controller: FileInputController) -> Self {
        self.map_props(|p| p.controller = Some(controller))
    }
}

struct ItemScope {
    root: Rc<PrimitiveInstance<FileInputApi>>,
    file: SelectedFile,
    key: SharedString,
}

/// Returns the file's native identity for a keyed item.
///
/// A local file uses its path. An in-memory selection has a unique synthetic
/// path. Cloning the selection keeps the same key.
#[must_use]
#[doc(alias = "fileKey")]
pub fn file_key(file: &SelectedFile) -> SharedString {
    if let Some(path) = file.path.to_str() {
        return path.to_owned().into();
    }
    // A real path cannot contain a NUL. Distinguish escaped non-UTF-8 paths
    // from a UTF-8 path that happens to contain the same textual escapes.
    format!(
        "\0{}",
        file.path.as_os_str().as_encoded_bytes().escape_ascii()
    )
    .into()
}

fn item_key(props: &FileInputItemProps) -> SharedString {
    props
        .value
        .clone()
        .or_else(|| props.file.as_ref().map(file_key))
        .unwrap_or_default()
}

fn item_state(
    p: &PartContext<FileInputApi, FileInputItemProps>,
    s: &FileInputStore,
) -> FileInputItemState {
    FileInputItemState {
        file: p.props.file.clone(),
        index: p
            .props
            .file
            .as_ref()
            .and_then(|file| s.public.value.iter().position(|f| f == file)),
        disabled: p.instance.disabled(),
    }
}

/// Definition of a selected file's item.
#[derive(Debug)]
pub struct ItemPart;
impl PartSpec for ItemPart {
    type Primitive = FileInputApi;
    type Props = FileInputItemProps;
    type State = FileInputItemState;
    fn slot() -> SlotDefinition<FileInputApi, Self::Props, Self::State> {
        SlotDefinition::<FileInputApi, Self::Props, _>::new("item", |s, p| item_state(p, s))
            .role(Role::ListItem)
            .key(item_key)
            .props(
                PropSchema::default()
                    .with("file", PropKind::Value)
                    .with("value", PropKind::String),
            )
            .focusable(|s, p| {
                if p.instance.disabled() {
                    return Focusable::No;
                }
                let item = item_state(p, s);
                if s.active
                    .as_ref()
                    .map_or(item.index == Some(0), |key| key == p.handle.key())
                {
                    Focusable::Tab
                } else {
                    Focusable::Programmatic
                }
            })
            .on_key_down(item_keys)
            .bind_native(|p, window, cx| {
                let store = p.instance.store().clone();
                let key = p.handle.key().clone();
                let focus = window.on_focus_in(p.handle.focus(), cx, move |_, _| {
                    store.update(vec!["active"], false, |s| s.active = Some(key.clone()));
                });
                crate::kernel::Subscription::new(move || drop(focus))
            })
    }
    fn provide(p: &PartContext<FileInputApi, Self::Props>) -> Scope {
        let scope = p.around.clone();
        if let Some(file) = &p.props.file {
            scope.with(Rc::new(ItemScope {
                root: p.instance.clone(),
                file: file.clone(),
                key: p.handle.key().clone(),
            }))
        } else {
            scope
        }
    }
}
/// An item representing a file.
pub type FileInputItem = PartElement<ItemPart>;

fn item_keys(
    p: &PartContext<FileInputApi, FileInputItemProps>,
    e: &gpui::KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    if p.instance.disabled() || !p.handle.focus().is_focused(window) {
        return;
    }
    let items = p.instance.context().parts().all("item");
    let index = items.iter().position(|item| item.key() == p.handle.key());
    let destination = match e.keystroke.key.as_str() {
        "up" | "left" => index
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| items.get(i)),
        "down" | "right" => index.and_then(|i| items.get(i + 1)),
        "home" => items.first(),
        "end" => items.last(),
        "delete" | "backspace" => {
            if let Some(file) = &p.props.file {
                remove_focused(p, file, Some(InputEvent::Key(e.clone())), window, cx);
            }
            window.prevent_default();
            return;
        }
        _ => return,
    };
    if let Some(item) = destination {
        item.focus().focus(window, cx);
        window.prevent_default();
    }
}

fn remove_focused(
    p: &PartContext<FileInputApi, FileInputItemProps>,
    file: &SelectedFile,
    event: Option<InputEvent>,
    window: &mut Window,
    cx: &mut App,
) {
    if p.instance.disabled() {
        return;
    }
    let old = p.instance.get_value();
    if p.instance.remove_file(
        file,
        FileInputChangeOptions {
            reason: Some(FileInputValueChangeReason::RemovePress),
            event,
        },
        cx,
    ) && p.handle.focus().contains_focused(window, cx)
    {
        let index = old.iter().position(|item| item == file).unwrap_or_default();
        let current = p.instance.get_value();
        if current == old {
            return;
        }
        let next = current.get(index).or_else(|| current.last());
        let target = next.and_then(|file| {
            p.instance
                .context()
                .parts()
                .all("item")
                .into_iter()
                .find(|item| {
                    item.props::<FileInputItemProps>()
                        .and_then(|p| p.file.clone())
                        .as_ref()
                        == Some(file)
                })
        });
        if let Some(target) = target {
            target.focus().focus(window, cx);
        } else {
            p.instance.focus(window, cx);
        }
    }
}

/// Definition of a selected file's remove button.
#[derive(Debug)]
pub struct RemovePart;
impl PartSpec for RemovePart {
    type Primitive = FileInputApi;
    type Props = FileInputItemProps;
    type State = FileInputItemRemoveState;
    fn slot() -> SlotDefinition<FileInputApi, Self::Props, Self::State> {
        SlotDefinition::<FileInputApi, Self::Props, _>::new("item-remove", |_, p| {
            FileInputItemRemoveState {
                disabled: p.instance.disabled(),
            }
        })
        .role(Role::Button)
        .props(
            PropSchema::default()
                .with("file", PropKind::Value)
                .with("value", PropKind::String),
        )
        .focusable(|_, p| {
            if p.instance.disabled() {
                Focusable::No
            } else {
                Focusable::Programmatic
            }
        })
        .attrs(|_, p| Attrs {
            disabled: p.instance.disabled(),
            label: remove_file_for(p).map(|f| format!("Remove {}", f.name()).into()),
            ..Attrs::default()
        })
        .press(|p, e, w, c| {
            if let Some(file) = remove_file_for(p) {
                remove_focused(
                    p,
                    &file,
                    e.event.map(|e: &ClickEvent| InputEvent::Click(e.clone())),
                    w,
                    c,
                );
            }
        })
    }
    fn key(props: &Self::Props, around: &Scope) -> SharedString {
        props
            .value
            .clone()
            .or_else(|| {
                let root = around.find::<PrimitiveInstance<FileInputApi>>()?;
                item_scope(around, &root).map(|item| item.key.clone())
            })
            .or_else(|| props.file.as_ref().map(file_key))
            .unwrap_or_default()
    }
}
/// A button that removes the surrounding item.
pub type FileInputItemRemove = PartElement<RemovePart>;

fn remove_file_for(p: &PartContext<FileInputApi, FileInputItemProps>) -> Option<SelectedFile> {
    p.props
        .file
        .clone()
        .or_else(|| item_scope(&p.around, &p.instance).map(|item| item.file.clone()))
}

fn item_scope(scope: &Scope, root: &Rc<PrimitiveInstance<FileInputApi>>) -> Option<Rc<ItemScope>> {
    scope.find_where(|item: &ItemScope| Rc::ptr_eq(&item.root, root))
}

macro_rules! file_prop {
    ($view:ident) => {
        impl $view {
            /// Sets the file associated with the part.
            #[must_use]
            pub fn file(self, file: SelectedFile) -> Self {
                self.map_props(|p| p.file = Some(file))
            }
            /// Sets the stable value used by the renderer.
            #[must_use]
            pub fn value(self, value: impl Into<SharedString>) -> Self {
                self.map_props(|p| p.value = Some(value.into()))
            }
        }
    };
}
file_prop!(FileInputItem);
file_prop!(FileInputItemRemove);

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "file_input")))]
mod tests;
