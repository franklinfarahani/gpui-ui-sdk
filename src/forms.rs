//! Upstream: `forms` in `@ui-sdk/core`, `packages/core/src/foundation/forms/index.ts`.
//!
//! Upstream `reasons: ["file-type", "virus"]` on a `FileRejection` is:
//!
//! ```
//! # use gpui_ui_sdk::forms::*;
//! let reasons = vec![FileRejectionReason::FileType, FileRejectionReason::Other("virus".into())];
//! ```
//!
//! Forced adaptations:
//!
//! - An open string union, `FileRejectionReason | (string & {})` → the
//!   [`FileRejectionReason`] enum plus `Other(SharedString)` for any other
//!   string: a Rust enum can't also be any string.
//!
//! Native form controls and explicit form coordination.

mod avatar;
mod checkbox;
mod files;

pub use avatar::*;
pub use checkbox::*;
pub use files::*;

use gpui::{
    AnyView, App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Role,
    SharedString, Subscription, Window, div, prelude::*, px, rgb,
};
use std::{path::PathBuf, rc::Rc};

/// A value submitted under a field's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormValue {
    /// A textual value.
    Text(SharedString),
    /// A selected local file.
    File(PathBuf),
    /// A selected file whose encoded contents are held in memory.
    FileBytes(InMemoryFile),
}

/// One constraint violation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// A machine-readable constraint name such as `valueMissing`.
    pub code: SharedString,
    /// The message presented to the user.
    pub message: SharedString,
}

impl Violation {
    /// Constructs a named constraint violation.
    pub fn new(code: impl Into<SharedString>, message: impl Into<SharedString>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// The contract for a GPUI entity participating in a form.
pub trait FormControl: Focusable + Sized + 'static {
    /// Supplies entries in submission order. Disabled controls return no entries.
    fn form_values(&self) -> Vec<FormValue>;
    /// Returns active violations. Controls barred from validation return no violations.
    fn violations(&self) -> Vec<Violation>;
    /// Called at submission time, including rejected submissions.
    fn on_submit(&mut self, _cx: &mut Context<Self>) {}
    /// Performs submission cleanup while the field is disabled, without submitting a value.
    fn on_disabled_submit(&mut self, _cx: &mut Context<Self>) {}
    /// Activates a control through its field label. Groups use the default focus behavior.
    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle(cx).focus(window, cx);
    }
    /// Applies disabled state inherited from a field.
    fn set_field_disabled(&mut self, _disabled: bool, _cx: &mut Context<Self>) {}
    /// Restores the current default.
    fn reset(&mut self, cx: &mut Context<Self>);
}

type LabelAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// A visible label associated with a GPUI control.
#[derive(IntoElement)]
pub struct Label {
    id: SharedString,
    text: SharedString,
    action: Option<LabelAction>,
}

impl std::fmt::Debug for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Label")
            .field("id", &self.id)
            .field("text", &self.text)
            .finish_non_exhaustive()
    }
}

impl Label {
    /// Creates a label with a stable ID in its containing view.
    pub fn new(id: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            action: None,
        }
    }

    /// Associates the label with a focus handle.
    #[must_use]
    pub fn for_control(mut self, target: FocusHandle) -> Self {
        self.action = Some(Rc::new(move |window, cx| target.focus(window, cx)));
        self
    }

    /// Associates the label with a control's activation behavior.
    #[must_use]
    pub fn for_entity<C: FormControl>(mut self, control: Entity<C>) -> Self {
        self.action = Some(Rc::new(move |window, cx| {
            control.update(cx, |control, cx| control.on_label_press(window, cx));
        }));
        self
    }
}

impl RenderOnce for Label {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .id(self.id)
            .role(Role::Label)
            .aria_label(self.text.clone())
            .child(self.text)
            .when_some(self.action, |element, action| {
                element
                    .cursor_pointer()
                    .on_click(move |_, window, cx| action(window, cx))
            })
    }
}

type ReadValues = Box<dyn Fn(&App) -> Vec<FormValue>>;
type ReadViolations = Box<dyn Fn(&App) -> Vec<Violation>>;
type SetDisabled = Rc<dyn Fn(bool, &mut App)>;

/// Custom error messages newly visible after a field's first render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldErrorAnnouncement(pub Vec<SharedString>);

/// A labeled control with a description and submission-driven error display.
pub struct Field {
    name: SharedString,
    label: SharedString,
    description: Option<SharedString>,
    control: AnyView,
    focus: Box<dyn Fn(&App) -> FocusHandle>,
    label_press: LabelAction,
    set_control_disabled: SetDisabled,
    disabled: bool,
    values: ReadValues,
    violations: ReadViolations,
    reset: Rc<dyn Fn(&mut App)>,
    submit: SetDisabled,
    shown: bool,
    invalid: Option<bool>,
    errors: Vec<(Option<SharedString>, SharedString)>,
    rendered_errors: Option<Vec<SharedString>>,
    quiet_next_render: bool,
    _observe: Subscription,
    _release: Subscription,
}

impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Field")
            .field("name", &self.name)
            .field("label", &self.label)
            .field("description", &self.description)
            .field("control", &self.control)
            .field("disabled", &self.disabled)
            .field("shown", &self.shown)
            .field("invalid", &self.invalid)
            .field("errors", &self.errors)
            .field("rendered_errors", &self.rendered_errors)
            .field("quiet_next_render", &self.quiet_next_render)
            .field("_observe", &self._observe)
            .field("_release", &self._release)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<FieldErrorAnnouncement> for Field {}

impl Field {
    /// Wraps a control. Supply the same accessible name to the control itself.
    pub fn new<C: FormControl + Render>(
        name: impl Into<SharedString>,
        label: impl Into<SharedString>,
        control: Entity<C>,
        cx: &mut Context<Self>,
    ) -> Self {
        let values = control.clone();
        let violations = control.clone();
        let reset = control.clone();
        let submit = control.clone();
        let focus = control.clone();
        let activate = control.clone();
        let disable = control.clone();
        let observe = cx.observe(&control, |_, _, cx| cx.notify());
        Self {
            name: name.into(),
            label: label.into(),
            description: None,
            control: control.into(),
            focus: Box::new(move |cx| focus.read(cx).focus_handle(cx)),
            label_press: Rc::new(move |window, cx| {
                activate.update(cx, |control, cx| control.on_label_press(window, cx));
            }),
            set_control_disabled: Rc::new(move |disabled, cx| {
                disable.update(cx, |control, cx| control.set_field_disabled(disabled, cx));
            }),
            disabled: false,
            values: Box::new(move |cx| values.read(cx).form_values()),
            violations: Box::new(move |cx| violations.read(cx).violations()),
            reset: Rc::new(move |cx| reset.update(cx, FormControl::reset)),
            submit: Rc::new(move |disabled, cx| {
                if disabled {
                    submit.update(cx, FormControl::on_disabled_submit);
                } else {
                    submit.update(cx, FormControl::on_submit);
                }
            }),
            shown: false,
            invalid: None,
            errors: Vec::new(),
            rendered_errors: None,
            quiet_next_render: false,
            _observe: observe,
            _release: cx.on_release(|field, cx| {
                if field.disabled {
                    (field.set_control_disabled)(false, cx);
                }
            }),
        }
    }

    /// Sets supporting text and exposes it as the group's accessible description.
    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Shows an application-supplied error whenever the field displays as invalid.
    #[must_use]
    pub fn error(mut self, message: impl Into<SharedString>) -> Self {
        self.errors.push((None, message.into()));
        self
    }

    /// Shows a custom message when the named constraint fails.
    #[must_use]
    pub fn error_for(
        mut self,
        code: impl Into<SharedString>,
        message: impl Into<SharedString>,
    ) -> Self {
        self.errors.push((Some(code.into()), message.into()));
        self
    }

    /// Updates the name used when submitting this field.
    pub fn set_name(&mut self, name: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.name = name.into();
        cx.notify();
    }

    /// Rebinds the field to a new control, retaining its presentation and submission settings.
    pub fn set_control<C: FormControl + Render>(
        &mut self,
        control: Entity<C>,
        cx: &mut Context<Self>,
    ) {
        let replacement = Self::new(self.name.clone(), self.label.clone(), control, cx);
        (self.set_control_disabled)(false, cx);
        self.control = replacement.control;
        self.focus = replacement.focus;
        self.label_press = replacement.label_press;
        self.values = replacement.values;
        self.violations = replacement.violations;
        self.reset = replacement.reset;
        self.submit = replacement.submit;
        self.set_control_disabled = replacement.set_control_disabled;
        self._observe = replacement._observe;
        (self.set_control_disabled)(self.disabled, cx);
        cx.notify();
    }

    /// Enables or disables the field and its participating control.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            (self.set_control_disabled)(disabled, cx);
            cx.notify();
        }
    }

    /// Replaces the configured application error messages.
    pub fn set_errors(
        &mut self,
        errors: Vec<(Option<SharedString>, SharedString)>,
        cx: &mut Context<Self>,
    ) {
        self.errors = errors;
        cx.notify();
    }

    /// Overrides the displayed validity. Clearing the override hides errors until submission.
    pub fn set_invalid(&mut self, invalid: Option<bool>, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            self.invalid = invalid;
            self.shown = false;
            cx.notify();
        }
    }

    /// Returns whether an error is visible.
    pub fn is_invalid(&self, cx: &App) -> bool {
        self.invalid
            .unwrap_or_else(|| self.shown && !self.disabled && !(self.violations)(cx).is_empty())
    }

    /// Returns whether the field has passed validation after it was revealed.
    pub fn is_valid(&self, cx: &App) -> bool {
        !self.disabled && self.invalid.is_none() && self.shown && (self.violations)(cx).is_empty()
    }

    /// Displays constraint validation until a reset or override change.
    pub fn reveal_validation(&mut self, cx: &mut Context<Self>) {
        self.shown = true;
        self.quiet_next_render = true;
        cx.notify();
    }
}

impl Focusable for Field {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        (self.focus)(cx)
    }
}

impl Field {
    fn custom_errors(&self, cx: &App) -> Vec<SharedString> {
        if !self.is_invalid(cx) {
            return Vec::new();
        }
        let violations = (self.violations)(cx);
        self.errors
            .iter()
            .filter(|(code, message)| {
                !message.trim().is_empty()
                    && code.as_ref().is_none_or(|code| {
                        self.invalid.is_none()
                            && violations.iter().any(|violation| &violation.code == code)
                    })
            })
            .map(|(_, message)| message.clone())
            .collect()
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let mut messages = self.custom_errors(cx);
        let quiet = std::mem::take(&mut self.quiet_next_render);
        let announce = self
            .rendered_errors
            .replace(messages.clone())
            .is_some_and(|previous| !quiet && !messages.is_empty() && messages != previous);
        if announce {
            cx.emit(FieldErrorAnnouncement(messages.clone()));
        }
        if self.is_invalid(cx) && self.invalid.is_none() && messages.is_empty() {
            messages.extend(
                (self.violations)(cx)
                    .into_iter()
                    .map(|violation| violation.message),
            );
        }
        let description = self
            .description
            .iter()
            .chain(messages.iter())
            .map(SharedString::as_ref)
            .collect::<Vec<_>>()
            .join(" ");
        let mut label = Label::new("field-label", self.label.clone());
        if !self.disabled {
            label.action = Some(self.label_press.clone());
        }
        div()
            .id("field")
            .role(Role::Group)
            .aria_label(self.label.clone())
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(!description.is_empty(), |element| {
                element.aria_description(description)
            })
            .child(label)
            .child(self.control.clone())
            .children(self.description.iter().cloned())
            .children(
                messages
                    .into_iter()
                    .enumerate()
                    .map(move |(index, message)| {
                        div()
                            .id(("error", index))
                            .when(announce, |element| element.role(Role::Alert))
                            .text_color(rgb(palette.danger))
                            .child(message)
                    }),
            )
    }
}

/// A collection of fields sharing submission, error reporting, and reset.
#[derive(Debug, Default)]
pub struct Form {
    fields: Vec<Entity<Field>>,
}

/// A submitted form's ordered entries, including repeated names.
pub type FormEntries = Vec<(SharedString, FormValue)>;

/// The violations of each invalid field in form order.
pub type FormErrors = Vec<(SharedString, Vec<Violation>)>;

impl Form {
    /// Creates an empty form.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a field once, in submission order.
    pub fn register(&mut self, field: Entity<Field>) {
        if !self.fields.contains(&field) {
            self.fields.push(field);
        }
    }

    /// Removes a field from form coordination.
    pub fn unregister(&mut self, field: &Entity<Field>) {
        self.fields.retain(|existing| existing != field);
    }

    /// Collects entries independently of validation.
    pub fn values(&self, cx: &App) -> FormEntries {
        self.fields
            .iter()
            .flat_map(|field| {
                let field = field.read(cx);
                let values = if field.disabled || field.name.is_empty() {
                    Vec::new()
                } else {
                    (field.values)(cx)
                };
                values.into_iter().map(|value| (field.name.clone(), value))
            })
            .collect()
    }

    /// Checks constraints without changing error presentation.
    pub fn validate(&self, cx: &App) -> FormErrors {
        self.invalid_fields(cx).map(|(_, error)| error).collect()
    }

    fn invalid_fields<'a>(
        &'a self,
        cx: &'a App,
    ) -> impl Iterator<Item = (Entity<Field>, (SharedString, Vec<Violation>))> + 'a {
        self.fields.iter().filter_map(|entity| {
            let field = entity.read(cx);
            if field.disabled {
                return None;
            }
            let violations = (field.violations)(cx);
            (!violations.is_empty()).then(|| (entity.clone(), (field.name.clone(), violations)))
        })
    }

    /// Returns the submitted entries, or reveals errors and focuses the first invalid field.
    ///
    /// # Errors
    ///
    /// Returns [`FormErrors`] with each enabled field's violations when any
    /// field is invalid.
    pub fn submit(&self, window: &mut Window, cx: &mut App) -> Result<FormEntries, FormErrors> {
        for field in &self.fields {
            let field = field.read(cx);
            let submit = field.submit.clone();
            let disabled = field.disabled;
            submit(disabled, cx);
        }
        let (fields, errors): (Vec<_>, FormErrors) = self.invalid_fields(cx).unzip();
        let Some(first) = fields.first() else {
            return Ok(self.values(cx));
        };
        let focus = first.read(cx).focus_handle(cx);
        for field in fields {
            field.update(cx, Field::reveal_validation);
        }
        focus.focus(window, cx);
        Err(errors)
    }

    /// Restores initial values and hides submission-driven errors.
    pub fn reset(&self, cx: &mut App) {
        for field in &self.fields {
            let reset = field.update(cx, |field, cx| {
                field.shown = false;
                field.quiet_next_render = true;
                cx.notify();
                field.reset.clone()
            });
            reset(cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "forms")))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualContext};

    #[gpui::test]
    fn form_reveals_errors_and_restores_default_values(cx: &mut TestAppContext) {
        let mut group = None;
        let (field, cx) = cx.add_window_view(|_, cx| {
            let control = cx.new(|cx| {
                CheckboxGroup::new(
                    "Options",
                    vec![
                        CheckboxOption {
                            disabled: true,
                            ..CheckboxOption::new("blocked", "Blocked")
                        },
                        CheckboxOption::new("a", "Option A"),
                    ],
                    CheckboxGroupOptions {
                        required: true,
                        ..Default::default()
                    },
                    cx,
                )
            });
            group = Some(control.clone());
            Field::new("options", "Options", control, cx)
        });
        let group = group.unwrap();
        let mut form = Form::new();
        form.register(field.clone());
        cx.update(|window, cx| {
            assert!(!field.read(cx).is_invalid(cx));
            assert_eq!(
                form.submit(window, cx).unwrap_err()[0].1[0].code,
                "valueMissing"
            );
            assert!(field.read(cx).is_invalid(cx));
            assert!(field.read(cx).focus_handle(cx).is_focused(window));
        });
        cx.simulate_keystrokes("space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        cx.update(|window, cx| {
            assert!(field.read(cx).is_valid(cx));
            assert_eq!(
                form.submit(window, cx).unwrap(),
                vec![("options".into(), FormValue::Text("a".into()))]
            );
            group.update(cx, |group, cx| assert!(group.set_value(&[], cx)));
            assert!(field.read(cx).is_invalid(cx));
            form.reset(cx);
            assert!(form.values(cx).is_empty());
            assert!(!field.read(cx).is_invalid(cx));
        });
    }

    #[gpui::test]
    fn checkbox_parent_and_form_ignore_disabled_options(cx: &mut TestAppContext) {
        let (group, cx) = cx.add_window_view(|_, cx| {
            let mut disabled = CheckboxOption::new("b", "Disabled");
            disabled.disabled = true;
            CheckboxGroup::new(
                "Options",
                vec![
                    CheckboxOption::new("a", "A"),
                    disabled,
                    CheckboxOption::new("c", "C"),
                ],
                CheckboxGroupOptions {
                    default_value: vec!["b".into(), "a".into()],
                    select_all: Some("All".into()),
                    ..Default::default()
                },
                cx,
            )
        });
        cx.update(|_, cx| {
            group.update(cx, |group, cx| {
                assert_eq!(group.parent_state(), gpui::Toggled::Mixed);
                assert_eq!(group.form_values(), vec![FormValue::Text("a".into())]);
                assert!(group.toggle_all(cx));
                assert_eq!(group.parent_state(), gpui::Toggled::True);
                assert_eq!(group.value(), &["a", "b", "c"]);
                assert!(group.toggle_all(cx));
                assert_eq!(group.value(), &["b"]);
                assert_eq!(group.parent_state(), gpui::Toggled::Mixed);
            })
        });
    }

    fn file(name: &str, mime: &str, size: u64) -> SelectedFile {
        SelectedFile {
            path: name.into(),
            relative_path: None,
            mime_type: mime.into(),
            size,
        }
    }

    #[gpui::test]
    fn file_select_reports_rules_and_preserves_previous_single_value(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|_, cx| {
            FileInput::new(
                "Select image",
                FileInputOptions {
                    accept: "image/*, .PDF".into(),
                    max_size: Some(5),
                    ..Default::default()
                },
                cx,
            )
        });
        let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::<FileChanged>::new()));
        let _subscription = cx.update(|_, cx| {
            let changes = changes.clone();
            cx.subscribe(&input, move |_, change: &FileChanged, _| {
                changes.borrow_mut().push(change.clone())
            })
        });
        let rejections = Rc::new(std::cell::RefCell::new(Vec::<FilesRejected>::new()));
        let _rejections = cx.update(|_, cx| {
            let rejections = rejections.clone();
            cx.subscribe(&input, move |_, event: &FilesRejected, _| {
                rejections.borrow_mut().push(event.clone());
            })
        });
        cx.update(|_, cx| {
            input.update(cx, |input, cx| {
                assert!(input.receive_files(vec![file("ok.PDF", "", 5)], cx));
                assert!(!input.receive_files(vec![file("bad.wav", "audio/wav", 6)], cx));
                assert_eq!(input.value()[0].name(), "ok.PDF");
                assert!(input.receive_files(
                    vec![
                        file("new.png", "image/png", 5),
                        file("extra.png", "image/png", 5)
                    ],
                    cx
                ));
                assert_eq!(input.value()[0].name(), "new.png");
            })
        });
        let changes = changes.borrow();
        assert_eq!(
            rejections.borrow()[0].rejected[0].reasons,
            [
                FileRejectionReason::FileType,
                FileRejectionReason::FileTooLarge
            ]
        );
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[1].removed[0].name(), "ok.PDF");
        assert_eq!(
            changes[1].rejected[0].reasons,
            [FileRejectionReason::TooManyFiles]
        );
        assert_eq!(rejections.borrow()[0].reason, FileChangeReason::Imperative);
    }

    #[gpui::test]
    fn keyboard_opens_native_prompt_and_cancellation_keeps_value(cx: &mut TestAppContext) {
        let (input, visual) = cx.add_window_view(|_, cx| {
            FileInput::new(
                "Open",
                FileInputOptions {
                    default_value: vec![file("prior.txt", "text/plain", 1)],
                    ..Default::default()
                },
                cx,
            )
        });
        visual.focus(&input);
        visual.simulate_keystrokes("enter");
        visual.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|options| {
            assert!(options.files);
            assert!(!options.multiple);
            None
        });
        cx.run_until_parked();
        assert_eq!(
            input.read_with(cx, |input, _| input.value()[0].name().to_owned()),
            "prior.txt"
        );
    }

    #[gpui::test]
    fn file_paste_validates_paths_and_ignores_plain_text(cx: &mut TestAppContext) {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let rejected = path.with_file_name("README.md");
        let (input, cx) = cx.add_window_view(|_, cx| {
            FileInput::new(
                "Paste",
                FileInputOptions {
                    accept: ".toml".into(),
                    multiple: true,
                    ..Default::default()
                },
                cx,
            )
        });
        cx.focus(&input);
        input.update(cx, |input, cx| {
            assert!(!input.paste_files(&gpui::ClipboardItem::new_string("Cargo.toml".into()), cx))
        });
        cx.update(|_, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem {
                entries: vec![gpui::ClipboardEntry::ExternalPaths(gpui::ExternalPaths(
                    [path.clone(), rejected].into_iter().collect(),
                ))],
            })
        });
        cx.simulate_keystrokes("ctrl-v");
        cx.run_until_parked();
        assert_eq!(
            input.read_with(cx, |input, _| input.form_values()),
            vec![FormValue::File(path)]
        );
    }

    fn image(bytes: &[u8]) -> gpui::Image {
        gpui::Image {
            format: gpui::ImageFormat::Png,
            bytes: bytes.into(),
            id: 1,
        }
    }

    #[gpui::test]
    fn clipboard_images_follow_the_paste_target_and_submit_bytes(cx: &mut TestAppContext) {
        mounted_paste_lifecycle(cx, None);
    }

    #[gpui::test]
    fn clipboard_reset_restores_the_default_attachment(cx: &mut TestAppContext) {
        mounted_paste_lifecycle(cx, Some(file("default.png", "image/png", 1)));
    }

    fn mounted_paste_lifecycle(cx: &mut TestAppContext, default: Option<SelectedFile>) {
        use crate::text::TextInput;

        struct Page {
            text: Entity<TextInput>,
            field: Entity<Field>,
            target: FocusHandle,
            input: Entity<FileInput>,
        }
        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(self.text.clone())
                    .child(self.field.clone())
                    .child(div().track_focus(&self.target))
            }
        }
        let (page, visual) = cx.add_window_view(|window, cx| {
            let text = cx.new(|cx| {
                TextInput::new("Description", window, cx).with_default_value("keep these words")
            });
            let target = cx.focus_handle();
            let input = cx.new(|cx| {
                let mut input = FileInput::new(
                    "Attachments",
                    FileInputOptions {
                        accept: ".png".into(),
                        max_size: Some(4),
                        required: true,
                        default_value: default.clone().into_iter().collect(),
                        ..Default::default()
                    },
                    cx,
                );
                let target = target.clone();
                input.set_paste_target(move |_| Some(target.clone()), cx);
                input
            });
            let field = cx.new(|cx| Field::new("attachments", "Attachments", input.clone(), cx));
            Page {
                text,
                field,
                target,
                input,
            }
        });
        let (field, input, text) = page.read_with(visual, |page, _| {
            (page.field.clone(), page.input.clone(), page.text.clone())
        });
        let primary = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        let paste = format!("{primary}-v");
        visual.focus(&text);
        visual.simulate_keystrokes("end shift-left shift-left shift-left shift-left shift-left");
        let mut form = Form::new();
        form.register(field);
        visual.update(|window, cx| {
            if default.is_none() {
                assert!(form.submit(window, cx).is_err());
            }
            page.read(cx).target.clone().focus(window, cx);
            cx.write_to_clipboard(gpui::ClipboardItem::new_string("ordinary text".into()));
        });
        let changes = Rc::new(std::cell::RefCell::new(Vec::<FileChanged>::new()));
        let _subscription = visual.update(|_, cx| {
            let changes = changes.clone();
            cx.subscribe(&input, move |_, change: &FileChanged, _| {
                changes.borrow_mut().push(change.clone());
            })
        });
        let rejections = Rc::new(std::cell::RefCell::new(Vec::<FilesRejected>::new()));
        let _rejections = visual.update(|_, cx| {
            let rejections = rejections.clone();
            cx.subscribe(&input, move |_, event: &FilesRejected, _| {
                rejections.borrow_mut().push(event.clone());
            })
        });
        visual.simulate_keystrokes(&paste);
        assert!(changes.borrow().is_empty());
        visual.update(|_, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image(&[1, 2, 3, 4])));
        });
        visual.simulate_keystrokes(&paste);
        assert_eq!(changes.borrow().len(), 1);
        assert_eq!(changes.borrow()[0].reason, FileChangeReason::Paste);
        assert_eq!(changes.borrow()[0].added[0].size, 4);
        let first_submission = vec![(
            "attachments".into(),
            FormValue::FileBytes(InMemoryFile {
                name: "image.png".into(),
                mime_type: "image/png".into(),
                bytes: [1, 2, 3, 4].into(),
            }),
        )];
        visual.update(|window, cx| {
            assert_eq!(form.submit(window, cx).unwrap(), first_submission);
        });
        visual.focus(&text);
        visual.simulate_keystrokes(&format!("{primary}-c"));
        visual.update(|window, cx| {
            assert_eq!(text.read(cx).value(), "keep these words");
            assert_eq!(
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .as_deref(),
                Some("words"),
            );
            page.read(cx).target.clone().focus(window, cx);
        });
        visual.update(|_, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image(&[1, 2, 3, 4, 5])));
        });
        visual.simulate_keystrokes(&paste);
        assert_eq!(
            rejections.borrow()[0].rejected[0].reasons,
            [FileRejectionReason::FileTooLarge]
        );
        assert_eq!(changes.borrow().len(), 1);
        visual.update(|window, cx| {
            assert_eq!(form.submit(window, cx).unwrap(), first_submission);
            let selected = input.read(cx).value()[0].clone();
            form.reset(cx);
            let expected = match default {
                Some(file) => vec![("attachments".into(), FormValue::File(file.path))],
                None => Vec::new(),
            };
            assert_eq!(form.values(cx), expected);
            assert!(input.read(cx).in_memory_file(&selected).is_none());
            assert!(!input.update(cx, |input, cx| input.set_value(vec![selected], cx)));
            assert_eq!(form.values(cx), expected);
        });
        assert_eq!(changes.borrow()[1].reason, FileChangeReason::Reset);
        visual.update(|window, cx| {
            page.read(cx).target.clone().focus(window, cx);
            cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image(&[8, 7, 6])));
        });
        visual.simulate_keystrokes(&paste);
        assert_eq!(changes.borrow().len(), 3);
        assert_eq!(changes.borrow()[2].reason, FileChangeReason::Paste);
        visual.update(|window, cx| {
            assert_eq!(
                form.submit(window, cx).unwrap(),
                vec![(
                    "attachments".into(),
                    FormValue::FileBytes(InMemoryFile {
                        name: "image.png".into(),
                        mime_type: "image/png".into(),
                        bytes: [8, 7, 6].into(),
                    }),
                )],
            );
        });
    }

    #[gpui::test]
    fn native_capture_uses_the_requested_camera_and_validates_the_result(cx: &mut TestAppContext) {
        mounted_camera_lifecycle(cx, false);
    }

    #[gpui::test]
    fn controlled_camera_reset_respects_the_owner(cx: &mut TestAppContext) {
        mounted_camera_lifecycle(cx, true);
    }

    fn mounted_camera_lifecycle(cx: &mut TestAppContext, controlled: bool) {
        let prior = file("prior.png", "image/png", 1);
        let photo_bytes = [9, 4, 2];
        let requests = Rc::new(std::cell::Cell::new(0));
        let mut input = None;
        let (field, visual) = cx.add_window_view(|_, cx| {
            let requests = requests.clone();
            let control = cx.new(|cx| {
                let control = FileInput::new(
                    "Camera",
                    FileInputOptions {
                        accept: "image/*".into(),
                        required: true,
                        default_value: vec![prior.clone()],
                        ..Default::default()
                    },
                    cx,
                )
                .with_capture(FileCapture::Environment, move |camera, _| {
                    assert_eq!(camera, FileCapture::Environment);
                    requests.set(requests.get() + 1);
                    gpui::Task::ready(Ok((requests.get() == 2).then(|| {
                        vec![gpui::Image {
                            format: gpui::ImageFormat::Jpeg,
                            bytes: photo_bytes.into(),
                            id: 2,
                        }]
                    })))
                });
                if controlled {
                    control.controlled_value(vec![prior.clone()], cx)
                } else {
                    control
                }
            });
            input = Some(control.clone());
            Field::new("camera", "Camera", control, cx)
        });
        let input = input.unwrap();
        let changes = Rc::new(std::cell::RefCell::new(Vec::<FileChanged>::new()));
        let _subscription = visual.update(|_, cx| {
            let changes = changes.clone();
            cx.subscribe(&input, move |_, change: &FileChanged, _| {
                changes.borrow_mut().push(change.clone());
            })
        });
        let mut form = Form::new();
        form.register(field);
        let default_submission = vec![("camera".into(), FormValue::File(prior.path.clone()))];

        visual.update(|window, cx| {
            assert_eq!(form.submit(window, cx).unwrap(), default_submission);
        });
        visual.focus(&input);
        let capture = |visual: &mut gpui::VisualTestContext| {
            visual.simulate_keystrokes("enter");
            visual.simulate_event(gpui::KeyUpEvent {
                keystroke: gpui::Keystroke::parse("enter").unwrap(),
            });
            visual.run_until_parked();
        };
        capture(visual);
        assert_eq!(requests.get(), 1);
        assert!(changes.borrow().is_empty());
        visual.update(|window, cx| {
            assert_eq!(input.read(cx).value(), std::slice::from_ref(&prior));
            assert_eq!(form.submit(window, cx).unwrap(), default_submission);
        });

        capture(visual);
        assert_eq!(requests.get(), 2);
        let captured = {
            let changes = changes.borrow();
            assert_eq!(changes.len(), 1);
            assert_eq!(changes[0].reason, FileChangeReason::Pick);
            let [captured] = changes[0].value.as_slice() else {
                panic!("expected one captured attachment");
            };
            captured.clone()
        };
        let photo_submission = vec![(
            "camera".into(),
            FormValue::FileBytes(InMemoryFile {
                name: "image.jpg".into(),
                mime_type: "image/jpeg".into(),
                bytes: photo_bytes.into(),
            }),
        )];
        visual.update(|window, cx| {
            if controlled {
                assert_eq!(form.submit(window, cx).unwrap(), default_submission);
                assert!(input.update(cx, |input, cx| input.sync_value(vec![captured.clone()], cx)));
            }
            assert_eq!(input.read(cx).value(), std::slice::from_ref(&captured));
            assert_eq!(form.submit(window, cx).unwrap(), photo_submission);
            form.reset(cx);
        });
        {
            let changes = changes.borrow();
            assert_eq!(changes.len(), 2);
            assert_eq!(changes[1].reason, FileChangeReason::Reset);
            assert_eq!(changes[1].value.as_slice(), std::slice::from_ref(&prior));
        }
        visual.update(|window, cx| {
            if controlled {
                assert_eq!(form.submit(window, cx).unwrap(), photo_submission);
                assert!(input.update(cx, |input, cx| input.sync_value(vec![prior.clone()], cx)));
            }
            assert_eq!(input.read(cx).value(), std::slice::from_ref(&prior));
            assert_eq!(form.submit(window, cx).unwrap(), default_submission);
            assert!(input.read(cx).in_memory_file(&captured).is_none());
            assert!(!input.update(cx, |input, cx| input.set_value(vec![captured], cx)));
            assert_eq!(form.submit(window, cx).unwrap(), default_submission);
        });
        assert!(!cx.did_prompt_for_paths());
    }

    #[gpui::test]
    fn native_file_drop_reads_metadata_and_submits_the_path(cx: &mut TestAppContext) {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let (input, cx) = cx.add_window_view(|_, cx| {
            FileInput::new(
                "Drop a file",
                FileInputOptions {
                    accept: ".toml".into(),
                    ..Default::default()
                },
                cx,
            )
        });
        cx.run_until_parked();
        let position = gpui::point(px(5.), px(5.));
        cx.simulate_event(gpui::FileDropEvent::Entered {
            position,
            paths: gpui::ExternalPaths([path.clone()].into_iter().collect()),
        });
        cx.simulate_event(gpui::FileDropEvent::Submit { position });
        cx.run_until_parked();
        assert_eq!(
            input.read_with(cx, |input, _| input.form_values()),
            vec![FormValue::File(path)]
        );
    }

    #[gpui::test]
    fn avatar_reports_failed_load_and_clears_to_idle(cx: &mut TestAppContext) {
        let (avatar, cx) = cx.add_window_view(|_, cx| {
            Avatar::new(
                "User",
                "US",
                Some(gpui::Resource::Embedded("missing-avatar.png".into())),
                std::time::Duration::ZERO,
                cx,
            )
        });
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(
            avatar.read_with(cx, |avatar, _| avatar.status()),
            AvatarStatus::Error
        );
        cx.update(|_, cx| avatar.update(cx, |avatar, cx| avatar.set_source(None, cx)));
        cx.run_until_parked();
        assert_eq!(
            avatar.read_with(cx, |avatar, _| avatar.status()),
            AvatarStatus::Idle
        );
    }

    #[gpui::test]
    fn controlled_file_form_validates_owner_value_and_proposes_reset_default(
        cx: &mut TestAppContext,
    ) {
        let original = file("owner.txt", "text/plain", 1);
        let mut input = None;
        let (field, visual) = cx.add_window_view(|_, cx| {
            let control = cx.new(|cx| {
                FileInput::new(
                    "Files",
                    FileInputOptions {
                        required: true,
                        ..Default::default()
                    },
                    cx,
                )
                .controlled_value(vec![original.clone()], cx)
            });
            input = Some(control.clone());
            Field::new("files", "Files", control, cx)
        });
        let input = input.unwrap();
        let changes = Rc::new(std::cell::RefCell::new(Vec::<FileChanged>::new()));
        let _subscription = visual.update(|_, cx| {
            let changes = changes.clone();
            cx.subscribe(&input, move |_, change: &FileChanged, _| {
                changes.borrow_mut().push(change.clone())
            })
        });
        let mut form = Form::new();
        form.register(field.clone());
        visual.update(|window, cx| {
            form.reset(cx);
            assert_eq!(input.read(cx).value(), std::slice::from_ref(&original));
            assert!(changes.borrow().is_empty());
            assert!(input.update(cx, |input, cx| input.remove(&original.path, cx)));
            assert_eq!(input.read(cx).value(), std::slice::from_ref(&original));
            assert_eq!(
                form.submit(window, cx).unwrap()[0].1,
                FormValue::File(original.path.clone())
            );
        });
        assert_eq!(changes.borrow()[0].value, []);
        visual.update(|window, cx| {
            input.update(cx, |input, cx| {
                assert!(input.sync_value(Vec::new(), cx));
                input.set_default_value(vec![original.clone()]);
            });
            assert_eq!(
                form.submit(window, cx).unwrap_err()[0].1[0].code,
                "valueMissing"
            );
            assert!(field.read(cx).is_invalid(cx));
            form.reset(cx);
            assert!(input.read(cx).value().is_empty());
            assert!(!field.read(cx).is_invalid(cx));
            assert_eq!(form.validate(cx)[0].1[0].code, "valueMissing");
        });
        assert_eq!(changes.borrow().len(), 2);
        assert_eq!(changes.borrow()[1].value, [original]);
        assert_eq!(changes.borrow()[1].reason, FileChangeReason::Reset);
    }

    #[gpui::test]
    fn field_label_follows_rebound_group_and_disabled_field_blocks_submission(
        cx: &mut TestAppContext,
    ) {
        fn group(cx: &mut Context<CheckboxGroup>) -> CheckboxGroup {
            CheckboxGroup::new(
                "Options",
                vec![CheckboxOption::new("a", "A"), CheckboxOption::new("b", "B")],
                CheckboxGroupOptions {
                    required: true,
                    ..Default::default()
                },
                cx,
            )
        }
        let mut controls = None;
        let (field, visual) = cx.add_window_view(|_, cx| {
            let first = cx.new(group);
            let second = cx.new(group);
            controls = Some((first.clone(), second));
            Field::new("old", "Options", first, cx)
        });
        let (first, second) = controls.unwrap();
        let mut form = Form::new();
        form.register(field.clone());
        visual.run_until_parked();
        let label = gpui::point(px(5.), px(5.));
        visual.simulate_click(label, gpui::Modifiers::default());
        visual.update(|window, cx| {
            assert!(first.read(cx).focus_handle(cx).is_focused(window));
            assert!(first.read(cx).value().is_empty());
            field.update(cx, |field, cx| {
                field.set_control(second.clone(), cx);
                field.set_name("new", cx);
            });
        });
        visual.run_until_parked();
        visual.simulate_click(label, gpui::Modifiers::default());
        visual.update(|window, cx| {
            assert!(second.read(cx).focus_handle(cx).is_focused(window));
            assert!(second.read(cx).value().is_empty());
            assert_eq!(form.submit(window, cx).unwrap_err()[0].0, "new");
            field.update(cx, |field, cx| field.set_disabled(true, cx));
            assert!(!second.update(cx, |group, cx| group.toggle(0, cx)));
            assert!(form.submit(window, cx).unwrap().is_empty());
            field.update(cx, |field, cx| field.set_disabled(false, cx));
            assert!(second.update(cx, |group, cx| group.toggle(0, cx)));
            assert_eq!(
                form.submit(window, cx).unwrap(),
                [("new".into(), FormValue::Text("a".into()))]
            );
        });
    }

    #[gpui::test]
    fn field_override_and_custom_errors_follow_live_validation(cx: &mut TestAppContext) {
        let (field, visual) = cx.add_window_view(|_, cx| {
            let input = cx.new(|cx| {
                FileInput::new(
                    "Files",
                    FileInputOptions {
                        required: true,
                        ..Default::default()
                    },
                    cx,
                )
            });
            Field::new("files", "Files", input, cx)
                .error_for("typeMismatch", "Wrong type")
                .error_for("valueMissing", "")
        });
        let mut form = Form::new();
        form.register(field.clone());
        let announcements = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = visual.update(|_, cx| {
            let announcements = announcements.clone();
            cx.subscribe(&field, move |_, event: &FieldErrorAnnouncement, _| {
                announcements.borrow_mut().push(event.clone())
            })
        });
        visual.run_until_parked();
        visual.update(|window, cx| {
            assert!(!field.read(cx).is_invalid(cx));
            assert!(form.submit(window, cx).is_err());
            assert!(field.read(cx).is_invalid(cx));
            assert!(field.read(cx).custom_errors(cx).is_empty());
        });
        visual.run_until_parked();
        assert!(announcements.borrow().is_empty());
        visual.update(|_, cx| {
            field.update(cx, |field, cx| {
                field.set_errors(
                    vec![(Some("valueMissing".into()), "Select an attachment.".into())],
                    cx,
                );
            })
        });
        visual.run_until_parked();
        assert_eq!(
            announcements.borrow().as_slice(),
            &[FieldErrorAnnouncement(vec!["Select an attachment.".into()])]
        );
        visual.update(|window, cx| {
            field.update(cx, |field, cx| {
                field.set_invalid(Some(false), cx);
                assert!(!field.is_invalid(cx));
                assert!(!field.is_valid(cx));
                field.set_invalid(Some(true), cx);
                assert!(field.is_invalid(cx));
                assert!(field.custom_errors(cx).is_empty());
                field.set_invalid(None, cx);
                assert!(!field.is_invalid(cx));
                assert!(field.focus_handle(cx).is_focused(window));
            })
        });
        visual.update(|window, cx| {
            assert!(form.submit(window, cx).is_err());
            assert!(field.read(cx).is_invalid(cx));
        });
        visual.run_until_parked();
        assert_eq!(announcements.borrow().len(), 1);
    }

    #[gpui::test]
    fn avatar_delayed_fallback_starts_when_mounted(cx: &mut TestAppContext) {
        use std::time::Duration;
        let clock = cx.executor().clone();
        let (avatar, visual) = cx.add_window_view(|_, cx| {
            let delay = Duration::from_millis(600);
            let avatar = Avatar::new("Ada", "AL", None, delay, cx);
            assert!(!avatar.shows_fallback());
            avatar
        });
        visual.run_until_parked();
        clock.advance_clock(Duration::from_millis(599));
        assert!(!avatar.read_with(visual, |avatar, _| avatar.shows_fallback()));
        clock.advance_clock(Duration::from_millis(1));
        visual.run_until_parked();
        assert!(avatar.read_with(visual, |avatar, _| avatar.shows_fallback()));
    }

    #[gpui::test]
    fn avatar_reads_asset_completion_and_preserves_image_during_source_change(
        cx: &mut TestAppContext,
    ) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("gpui-avatar-{}-{stamp}.png", std::process::id()));
        let pixel = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 80,
            224, 240, 31, 0, 6, 148, 2, 160, 93, 149, 114, 192, 0, 0, 0, 0, 73, 69, 78, 68, 174,
            66, 96, 130,
        ];
        std::fs::write(&path, pixel).unwrap();

        let (avatar, visual) = cx.add_window_view(|_, cx| {
            let avatar = Avatar::new(
                "Ada",
                "AL",
                Some(path.clone().into()),
                std::time::Duration::ZERO,
                cx,
            );
            assert!(avatar.shows_fallback());
            avatar
        });
        visual.run_until_parked();
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        let load = avatar.read_with(visual, |avatar, _| {
            (avatar.status(), avatar.shows_fallback())
        });
        std::fs::remove_file(path).unwrap();
        assert_eq!(load, (AvatarStatus::Loaded, false));

        visual.update(|_, cx| {
            avatar.update(cx, |avatar, cx| {
                avatar.set_source(
                    Some(gpui::Resource::Embedded("missing-replacement.png".into())),
                    cx,
                );
                assert_eq!(avatar.status(), AvatarStatus::Loaded);
                assert!(!avatar.shows_fallback());
            })
        });
        visual.run_until_parked();
        visual.update(|window, _| window.refresh());
        visual.run_until_parked();
        assert_eq!(
            avatar.read_with(visual, |avatar, _| avatar.status()),
            AvatarStatus::Error
        );
        assert!(avatar.read_with(visual, |avatar, _| avatar.shows_fallback()));
    }
}
