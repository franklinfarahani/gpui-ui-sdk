//! Form: what a browser's `<form>` does for the controls inside it. GPUI has no
//! form, so this stands in for it: it validates its controls, collects what they
//! submit, and resets them.

use crate::{
    foundation::forms::{Control, ControlKind, Members, Owner},
    kernel::{
        Controller, Primitive, PrimitiveContext, PrimitiveInstance, Scope, create_controller,
    },
    parts::{FormWindow, Provide, use_instance},
};
use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, Interactivity, IntoElement, KeyDownEvent,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, StyleRefinement, Styled,
    Window, WindowId, accesskit::Role, div,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    panic::Location,
    rc::{Rc, Weak},
};

pub use crate::foundation::forms::FormData;

type OnSubmit = Rc<dyn Fn(&FormData, &mut Window, &mut App)>;
type OnReset = Rc<dyn Fn(&mut Window, &mut App)>;

/// The form's options.
#[derive(Clone, Default)]
pub struct FormOptions {
    controller: Option<FormController>,
    name: Option<SharedString>,
    no_validate: bool,
    on_submit: Option<OnSubmit>,
    on_reset: Option<OnReset>,
}

impl std::fmt::Debug for FormOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormOptions")
            .field("name", &self.name)
            .field("controller", &self.controller)
            .field("no_validate", &self.no_validate)
            .finish_non_exhaustive()
    }
}

/// The form's API, which its controls and buttons call.
pub struct FormApi {
    context: PrimitiveContext<Self>,
    pub(crate) controls: Members<dyn Control>,
    pub(crate) owners: Members<dyn Owner>,
}

impl std::fmt::Debug for FormApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormApi")
            .field("context", &self.context)
            .finish_non_exhaustive()
    }
}

impl Primitive for FormApi {
    const NAME: &'static str = "form";
    type Options = FormOptions;
    type State = ();
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn state(_: &FormOptions) {}

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            controls: Members::default(),
            owners: Members::default(),
        }
    }
}

type NamedForms = HashMap<(WindowId, SharedString), Weak<PrimitiveInstance<FormApi>>>;

thread_local! {
    static NAMED: RefCell<NamedForms> = RefCell::default();
}

/// The form a control belongs to: the one its `form` option names, else the
/// one around it.
pub(crate) fn form_of(
    named: Option<&SharedString>,
    scope: &Scope,
) -> Option<Rc<PrimitiveInstance<FormApi>>> {
    match named {
        Some(name) => {
            let window = scope.find::<FormWindow>()?.0;
            NAMED.with_borrow(|named| {
                named
                    .get(&(window, name.clone()))
                    .and_then(Weak::upgrade)
                    .filter(|form| form.options().name.as_ref() == Some(name))
            })
        }
        None => scope.find::<PrimitiveInstance<FormApi>>(),
    }
}

impl FormApi {
    /// Validates the controls, then submits what they hold, as a browser's
    /// `requestSubmit` does. A submit button passes itself.
    pub(crate) fn request_submit(&self, window: &mut Window, cx: &mut App) {
        let controls = self.controls.live();
        let options = self.context.options();
        if !options.no_validate {
            let invalid: Vec<_> = controls
                .iter()
                .filter(|control| control.validates() && !control.validity().is_valid())
                .cloned()
                .collect();
            if let Some(first) = invalid.first() {
                for owner in self.owners.live() {
                    owner.invalid(&invalid, cx);
                }
                // The browser focuses the first invalid control and shows its
                // message there. Fields show their own.
                first.focus(window, cx);
                return;
            }
        }
        for control in &controls {
            control.before_submit(window, cx);
        }
        let mut data = FormData::default();
        for control in controls.iter().filter(|control| !control.disabled()) {
            control.entries(&mut data);
        }
        if let Some(on_submit) = &options.on_submit {
            on_submit(&data, window, cx);
        }
    }

    /// Puts every control back to its default value.
    pub(crate) fn reset(&self, window: &mut Window, cx: &mut App) {
        if let Some(on_reset) = &self.context.options().on_reset {
            on_reset(window, cx);
        }
        for control in self.controls.live() {
            control.reset(window, cx);
        }
        for owner in self.owners.live() {
            owner.reset(cx);
        }
    }

    /// Called by the form-bound control while dispatching its Enter keydown.
    pub(crate) fn submit_on_enter(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        // GPUI Web uses propagation to cancel the DOM keydown. Otherwise
        // beforeinput replays even a repeat or modified key as a fresh Enter.
        #[cfg(target_family = "wasm")]
        cx.stop_propagation();
        if event.keystroke.modifiers.modified() || window.default_prevented() {
            return;
        }
        window.prevent_default();
        if !event.is_held {
            self.submit_implicitly(window, cx);
        }
    }

    /// Enter in a control: presses the first submit button, or submits a form
    /// without one when it has at most one text field.
    pub(crate) fn submit_implicitly(&self, window: &mut Window, cx: &mut App) {
        let controls = self.controls.live();
        let button = controls
            .iter()
            .find(|control| control.kind() == ControlKind::Submit);
        if let Some(button) = button {
            if !button.disabled() {
                button.click(window, cx);
            }
            return;
        }
        let texts = controls
            .iter()
            .filter(|control| control.kind() == ControlKind::Text)
            .count();
        if texts <= 1 {
            self.request_submit(window, cx);
        }
    }
}

/// Submits and resets a form from outside it.
#[derive(Debug, Clone, Default)]
pub struct FormController(Controller<FormApi>);

impl FormController {
    /// Makes a controller to pass to [`Form::controller`].
    #[must_use]
    pub fn new() -> Self {
        Self(create_controller())
    }

    /// Validates the form and submits it, as a submit button does.
    pub fn submit(&self, window: &mut Window, cx: &mut App) {
        if let Some(form) = self.0.instance() {
            form.request_submit(window, cx);
        }
    }

    /// Resets the form, as a reset button does.
    pub fn reset(&self, window: &mut Window, cx: &mut App) {
        if let Some(form) = self.0.instance() {
            form.reset(window, cx);
        }
    }
}

/// Groups controls that submit together, as a browser's `<form>`.
#[derive(IntoElement)]
pub struct Form {
    id: ElementId,
    options: FormOptions,
    host: Div,
    children: Vec<AnyElement>,
}

impl std::fmt::Debug for Form {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Form")
            .field("id", &self.id)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl Form {
    /// Makes a form.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self {
            id: ElementId::CodeLocation(*Location::caller()),
            options: FormOptions::default(),
            host: div(),
            children: Vec::new(),
        }
    }

    /// Names the form, so controls outside it can join it with their `form`
    /// option, as a browser's form `id` does.
    #[must_use]
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        let id = id.into();
        self.id = ElementId::Name(id.clone());
        self.options.name = Some(id);
        self
    }

    /// Submits without validating the controls first.
    #[must_use]
    pub fn no_validate(mut self, no_validate: bool) -> Self {
        self.options.no_validate = no_validate;
        self
    }

    /// Called with what the controls submit, once they are all valid.
    #[must_use]
    pub fn on_submit(
        mut self,
        on_submit: impl Fn(&FormData, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.options.on_submit = Some(Rc::new(on_submit));
        self
    }

    /// Called as the form resets, before its controls do.
    #[must_use]
    pub fn on_reset(mut self, on_reset: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.options.on_reset = Some(Rc::new(on_reset));
        self
    }

    /// Submits and resets the form from outside it.
    #[must_use]
    pub fn controller(mut self, controller: &FormController) -> Self {
        self.options.controller = Some(controller.clone());
        self
    }
}

impl Styled for Form {
    fn style(&mut self) -> &mut StyleRefinement {
        self.host.style()
    }
}

impl InteractiveElement for Form {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.host.interactivity()
    }
}

impl ParentElement for Form {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Form {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let name = self.options.name.clone();
        let previous = self
            .options
            .controller
            .as_ref()
            .and_then(|c| c.0.instance())
            .and_then(|form| form.options().name.clone().map(|name| (name, form)));
        let (form, id) = use_instance::<FormApi>(self.id, self.options, window, cx);
        let window_id = window.window_handle().window_id();
        let name_changed = NAMED.with_borrow_mut(|named| {
            if let Some((old, previous)) = previous
                && Some(&old) != name.as_ref()
            {
                let key = (window_id, old);
                if named
                    .get(&key)
                    .is_some_and(|entry| entry.as_ptr() == Rc::as_ptr(&previous))
                {
                    named.remove(&key);
                }
            }
            let Some(name) = name else { return false };
            let key = (window_id, name);
            if named
                .get(&key)
                .is_some_and(|entry| entry.as_ptr() == Rc::as_ptr(&form))
            {
                return false;
            }
            named.retain(|_, entry| entry.strong_count() != 0);
            named.insert(key, Rc::downgrade(&form));
            true
        });
        if name_changed {
            // A control before its form may already have laid out in this frame.
            window.on_next_frame(|window, _| window.refresh());
        }
        // Cached views lay out their controls in prepaint, after ordinary
        // siblings have registered. Reconcile once the traversal is known.
        let drawn = Rc::downgrade(&form);
        let draw = crate::parts::current_draw();
        cx.defer(move |_| {
            if let Some(form) = drawn.upgrade() {
                form.controls.finish_draw(draw);
            }
        });
        Scope::for_window(window)
            .with(form)
            .wrap(self.host.id(id).role(Role::Form).children(self.children))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "form")))]
mod tests;
