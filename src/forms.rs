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

/// Identifier used when associating an external label with its field's control.
#[must_use]
#[doc(alias = "fieldControlId")]
pub fn field_control_id(field_id: &str) -> String {
    format!("{field_id}-control")
}

/// Refresh field parts after a native control reports new validity.
#[doc(alias = "validityChanged")]
pub fn validity_changed(
    field: &crate::kernel::PrimitiveInstance<crate::field::FieldApi>,
    cx: &mut gpui::App,
) {
    field.context().notify(cx);
}

mod checkbox;
mod files;
mod hints;
mod toggle;

pub use checkbox::*;
pub use files::*;
pub use hints::*;
pub use toggle::*;

use gpui::{
    AnyView, App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Role,
    SharedString, Subscription, Window, div, prelude::*,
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
        let label = div()
            .id("field-label")
            .role(Role::Label)
            .aria_label(self.label.clone())
            .child(self.label.clone())
            .when(!self.disabled, |label| {
                let action = self.label_press.clone();
                label.on_click(move |_, window, cx| action(window, cx))
            });
        div()
            .id("field")
            .role(Role::Group)
            .aria_label(self.label.clone())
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
    use gpui::{TestAppContext, px};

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
                CheckboxGroup::new(
                    "Files",
                    vec![CheckboxOption::new("yes", "Attachment received")],
                    CheckboxGroupOptions {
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
}
