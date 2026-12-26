//! Entity fixtures retained to exercise older editor and overlay regressions.
//! Production form ownership lives in `crate::form` and `crate::field`.

use super::{FormControl, FormEntries, FormValue};
use gpui::{
    AnyView, App, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Role,
    SharedString, Subscription, Window, div, prelude::*,
};
use std::rc::Rc;

/// One constraint violation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Violation {
    /// A machine-readable constraint name such as `valueMissing`.
    pub(crate) code: SharedString,
    /// The message presented to the user.
    pub(crate) message: SharedString,
}

impl Violation {
    /// Constructs a named constraint violation.
    pub(crate) fn new(code: impl Into<SharedString>, message: impl Into<SharedString>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

type LabelAction = Rc<dyn Fn(&mut Window, &mut App)>;

type ReadValues = Box<dyn Fn(&App) -> Vec<FormValue>>;
type ReadViolations = Box<dyn Fn(&App) -> Vec<Violation>>;
type SetDisabled = Rc<dyn Fn(bool, &mut App)>;

/// Custom error messages newly visible after a field's first render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldErrorAnnouncement(pub(crate) Vec<SharedString>);

/// A labeled control with a description and submission-driven error display.
pub(crate) struct Field {
    name: SharedString,
    label: SharedString,
    control: AnyView,
    focus: Box<dyn Fn(&App) -> FocusHandle>,
    label_press: LabelAction,
    set_control_disabled: SetDisabled,
    disabled: bool,
    values: ReadValues,
    violations: ReadViolations,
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
    pub(crate) fn new<C: FormControl + Render>(
        name: impl Into<SharedString>,
        label: impl Into<SharedString>,
        control: Entity<C>,
        cx: &mut Context<Self>,
    ) -> Self {
        let values = control.clone();
        let violations = control.clone();
        let submit = control.clone();
        let focus = control.clone();
        let activate = control.clone();
        let disable = control.clone();
        let observe = cx.observe(&control, |_, _, cx| cx.notify());
        Self {
            name: name.into(),
            label: label.into(),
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

    /// Shows a custom message when the named constraint fails.
    #[must_use]
    pub(crate) fn error_for(
        mut self,
        code: impl Into<SharedString>,
        message: impl Into<SharedString>,
    ) -> Self {
        self.errors.push((Some(code.into()), message.into()));
        self
    }

    /// Updates the name used when submitting this field.
    pub(crate) fn set_name(&mut self, name: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.name = name.into();
        cx.notify();
    }

    /// Rebinds the field to a new control, retaining its presentation and submission settings.
    pub(crate) fn set_control<C: FormControl + Render>(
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
        self.submit = replacement.submit;
        self.set_control_disabled = replacement.set_control_disabled;
        self._observe = replacement._observe;
        (self.set_control_disabled)(self.disabled, cx);
        cx.notify();
    }

    /// Enables or disables the field and its participating control.
    pub(crate) fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            (self.set_control_disabled)(disabled, cx);
            cx.notify();
        }
    }

    /// Replaces the configured application error messages.
    pub(crate) fn set_errors(
        &mut self,
        errors: Vec<(Option<SharedString>, SharedString)>,
        cx: &mut Context<Self>,
    ) {
        self.errors = errors;
        cx.notify();
    }

    /// Overrides the displayed validity. Clearing the override hides errors until submission.
    pub(crate) fn set_invalid(&mut self, invalid: Option<bool>, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            self.invalid = invalid;
            self.shown = false;
            cx.notify();
        }
    }

    /// Returns whether an error is visible.
    pub(crate) fn is_invalid(&self, cx: &App) -> bool {
        self.invalid
            .unwrap_or_else(|| self.shown && !self.disabled && !(self.violations)(cx).is_empty())
    }

    /// Returns whether the field has passed validation after it was revealed.
    pub(crate) fn is_valid(&self, cx: &App) -> bool {
        !self.disabled && self.invalid.is_none() && self.shown && (self.violations)(cx).is_empty()
    }

    /// Displays constraint validation until a reset or override change.
    pub(crate) fn reveal_validation(&mut self, cx: &mut Context<Self>) {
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
        let description = messages
            .iter()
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
pub(crate) struct Form {
    fields: Vec<Entity<Field>>,
}

/// The violations of each invalid field in form order.
pub(crate) type FormErrors = Vec<(SharedString, Vec<Violation>)>;

impl Form {
    /// Creates an empty form.
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Registers a field once, in submission order.
    pub(crate) fn register(&mut self, field: Entity<Field>) {
        if !self.fields.contains(&field) {
            self.fields.push(field);
        }
    }

    /// Collects entries independently of validation.
    pub(crate) fn values(&self, cx: &App) -> FormEntries {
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
    pub(crate) fn submit(
        &self,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<FormEntries, FormErrors> {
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
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "forms")))]
mod tests {
    use super::*;
    use crate::{forms::*, text::TextInput};
    use gpui::{TestAppContext, px};

    #[gpui::test]
    fn legacy_field_label_follows_rebound_control_and_disabled_field_blocks_submission(
        cx: &mut TestAppContext,
    ) {
        let mut controls = None;
        let (field, visual) = cx.add_window_view(|window, cx| {
            let make_input = |cx: &mut Context<TextInput>| {
                let mut input = TextInput::new("Options", window, cx);
                input.set_required(true, cx);
                input
            };
            let mut make_input = make_input;
            let first = cx.new(&mut make_input);
            let second = cx.new(make_input);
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
            assert!(second.read(cx).value().is_empty());
            assert!(form.submit(window, cx).unwrap().is_empty());
            field.update(cx, |field, cx| field.set_disabled(false, cx));
            second.update(cx, |input, cx| input.set_value("a", cx));
            assert_eq!(
                form.submit(window, cx).unwrap(),
                [("new".into(), FormValue::Text("a".into()))]
            );
        });
    }

    #[gpui::test]
    fn field_override_and_custom_errors_follow_live_validation(cx: &mut TestAppContext) {
        let (field, visual) = cx.add_window_view(|window, cx| {
            let input = cx.new(|cx| {
                let mut input = TextInput::new("Files", window, cx);
                input.set_required(true, cx);
                input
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
