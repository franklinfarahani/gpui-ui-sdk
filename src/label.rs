//! Upstream: `label` in `@ui-sdk/core`, `packages/core/src/components/label/label.ts`.
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::label::*;
//! # fn email() -> impl IntoElement {
//! Label::new().html_for("email").child("Email")
//! # }
//! ```
//!
//! Label: names a control, and activates it when pressed. It names the control
//! inside it, or the one its `html_for` points at by id.

use crate::{
    foundation::forms::{Control, Members},
    kernel::{PartContext, Primitive, PrimitiveContext, PrimitiveInstance, SlotDefinition},
    parts::{NamedRoot, PartSpec, Root, RootPart},
};
use gpui::{App, SharedString, Window, accesskit::Role};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
};

/// The label's options.
#[derive(Debug, Clone, Default)]
pub struct LabelOptions {
    /// Enable diagnostics.
    pub debug: bool,
    html_for: Option<SharedString>,
}

/// The label's API.
pub struct LabelApi {
    context: PrimitiveContext<Self>,
    inside: Members<dyn Control>,
}

impl std::fmt::Debug for LabelApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LabelApi")
            .field("context", &self.context)
            .finish_non_exhaustive()
    }
}

/// Core definition of Label.
pub type LabelPrimitive = LabelApi;
impl LabelApi {
    /// Declared option types.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        crate::kernel::PropSchema::default()
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(LabelPart::slot())
    }
}
impl Primitive for LabelApi {
    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }
    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }

    const NAME: &'static str = "label";
    type Options = LabelOptions;
    type State = Option<SharedString>;
    type Key = ();

    fn state(_: &LabelOptions) -> Option<SharedString> {
        None
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            inside: Members::default(),
        }
    }
}

thread_local! {
    static BY_ID: RefCell<HashMap<NamedRoot, Weak<dyn Control>>> = RefCell::default();
    static LABELS: RefCell<HashMap<NamedRoot, Weak<PrimitiveInstance<LabelApi>>>> = RefCell::default();
}

impl LabelApi {
    /// What the label says.
    pub fn text(&self) -> Option<SharedString> {
        self.context.store().get()
    }

    fn control(&self, window: &Window) -> Option<Rc<dyn Control>> {
        match &self.context.options().html_for {
            Some(id) => {
                let target = NamedRoot(window.window_handle().window_id(), id.clone());
                BY_ID.with(|controls| controls.borrow().get(&target).and_then(Weak::upgrade))
            }
            None => self.inside.live().into_iter().next(),
        }
    }
}

/// The labels that name a control: the one around it, unless that one points
/// elsewhere, and those whose `html_for` is its id.
pub(crate) fn labels_of(
    around: Option<Rc<PrimitiveInstance<LabelApi>>>,
    id: Option<&NamedRoot>,
) -> Vec<Rc<PrimitiveInstance<LabelApi>>> {
    let mut labels: Vec<_> = around
        .filter(|label| label.options().html_for.is_none())
        .into_iter()
        .collect();
    if let Some(id) = id
        && let Some(label) = LABELS.with(|labels| labels.borrow().get(id).and_then(Weak::upgrade))
    {
        labels.push(label);
    }
    labels
}

/// Lets labels find the control.
pub(crate) fn join(
    labels: &[Rc<PrimitiveInstance<LabelApi>>],
    control: &Rc<dyn Control>,
    id: Option<&NamedRoot>,
) {
    for label in labels {
        label.inside.join(control);
    }
    if let Some(id) = id {
        BY_ID.with(|controls| {
            let mut controls = controls.borrow_mut();
            let weak = Rc::downgrade(control);
            if controls
                .get(id)
                .is_some_and(|existing| existing.ptr_eq(&weak))
            {
                return;
            }
            controls.retain(|_, existing| existing.strong_count() > 0 && !existing.ptr_eq(&weak));
            controls.insert(id.clone(), weak);
        });
    }
}

/// The part behind [`Label`].
#[derive(Debug)]
pub struct LabelPart;

impl PartSpec for LabelPart {
    type Primitive = LabelApi;
    type Props = ();
    type State = ();

    fn slot() -> SlotDefinition<LabelApi, (), ()> {
        SlotDefinition::new("root", |_, _: &PartContext<LabelApi, ()>| ())
            .role(Role::Label)
            .on_mouse_down(|part, event, window, _| {
                // A double press doesn't select the label's text, and focus
                // stays where the press sends it.
                let inside = part
                    .instance
                    .control(window)
                    .and_then(|control| control.bounds());
                if !inside.is_some_and(|bounds| bounds.contains(&event.position)) {
                    window.prevent_default();
                }
            })
            .press(|part: &PartContext<LabelApi, ()>, press, window, cx| {
                let Some(control) = part.instance.control(window) else {
                    return;
                };
                // A press on the control itself is the control's own.
                let at = press.event.and_then(|event| event.mouse_position());
                let bounds = control.bounds();
                if let (Some(at), Some(bounds)) = (at, bounds)
                    && bounds.contains(&at)
                {
                    return;
                }
                if !control.disabled() {
                    control.activate(window, cx);
                }
            })
    }

    fn bind(part: &PartContext<LabelApi, ()>, text: SharedString, _: &mut Window, cx: &mut App) {
        let context = part.instance.context();
        if context.store().update(vec![()], false, |label| {
            *label = (!text.is_empty()).then_some(text)
        }) {
            // The control may have laid out before its label.
            context.notify(cx);
        }
    }
}

impl RootPart for LabelPart {
    fn rendered(
        label: &Rc<PrimitiveInstance<LabelApi>>,
        _: &crate::kernel::Scope,
        window: &mut Window,
        _: &mut App,
    ) {
        LABELS.with(|labels| {
            let mut labels = labels.borrow_mut();
            let weak = Rc::downgrade(label);
            labels.retain(|_, existing| existing.strong_count() > 0 && !existing.ptr_eq(&weak));
            if let Some(id) = &label.options().html_for {
                labels.insert(
                    NamedRoot(window.window_handle().window_id(), id.clone()),
                    weak,
                );
            }
        });
    }
}

/// Text that names a control: the one inside it, or the one
/// [`html_for`](Self::html_for) points at. A press on it activates the control.
pub type Label = Root<LabelPart>;

impl Label {
    /// Enables primitive diagnostics.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.debug = debug)
    }

    /// Makes a label.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(LabelOptions::default())
    }

    /// Names the control whose `id` this is, instead of the one inside.
    #[must_use]
    pub fn html_for(self, id: impl Into<SharedString>) -> Self {
        let id = id.into();
        self.set(|options| options.html_for = Some(id))
    }
}
