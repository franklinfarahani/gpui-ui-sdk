//! Field: names a control and tells it that it is disabled or invalid.
//!
//! Only what `Select` needs is here. Upstream's description, error and
//! validation parts are in issue 01's follow-up work.

use crate::{
    kernel::{Instance, PartContext, Primitive, PrimitiveContext, Scope, Slot},
    parts::{PartElement, PartSpec, Provide, use_instance},
};
use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, Interactivity, IntoElement, ParentElement,
    RenderOnce, SharedString, StyleRefinement, Styled, Window, accesskit::Role, div,
};
use std::{cell::RefCell, panic::Location, rc::Rc};

type Activate = Rc<dyn Fn(&mut Window, &mut App)>;

/// The field's options.
#[derive(Clone, Default)]
pub struct FieldOptions {
    disabled: bool,
    invalid: bool,
}

/// What the field's parts show.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldState {
    /// Whether the control is disabled.
    pub disabled: bool,
    /// Whether the control's value is invalid.
    pub invalid: bool,
}

/// The field's API. A control inside the field reads its name and state here.
pub struct FieldApi {
    context: PrimitiveContext<Self>,
    control: RefCell<Option<Activate>>,
}

impl Primitive for FieldApi {
    const NAME: &'static str = "field";
    type Options = FieldOptions;
    type State = Option<SharedString>;
    type Key = ();

    fn state(_: &FieldOptions) -> Option<SharedString> {
        None
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            control: RefCell::default(),
        }
    }
}

impl FieldApi {
    fn field_state(&self) -> FieldState {
        let options = self.context.options();
        FieldState {
            disabled: options.disabled,
            invalid: options.invalid,
        }
    }

    /// What the field's label says.
    pub fn label(&self) -> Option<SharedString> {
        self.context.store().get()
    }

    /// Whether the field disables its control.
    pub fn is_disabled(&self) -> bool {
        self.context.options().disabled
    }

    /// Whether the field says its control's value is invalid.
    pub fn is_invalid(&self) -> bool {
        self.context.options().invalid
    }

    /// Sets what a press on the label does. The control inside calls it as it renders.
    pub fn connect(&self, activate: impl Fn(&mut Window, &mut App) + 'static) {
        self.control.replace(Some(Rc::new(activate)));
    }
}

/// The part behind [`FieldLabel`].
pub struct LabelPart;

impl PartSpec for LabelPart {
    type Primitive = FieldApi;
    type Props = ();
    type State = FieldState;

    fn slot() -> Slot<FieldApi, (), FieldState> {
        Slot::new("label", |_, part: &PartContext<FieldApi, ()>| {
            part.instance.field_state()
        })
        .role(Role::Label)
        .on_mouse_down(|part, _, window, cx| {
            let activate = part.instance.control.borrow().clone();
            if let Some(activate) = activate {
                // GPUI would otherwise take focus away from the control again.
                window.prevent_default();
                activate(window, cx);
            }
        })
    }

    fn bind(part: &PartContext<FieldApi, ()>, text: SharedString, _: &mut Window, cx: &mut App) {
        let context = part.instance.context();
        let named = context.store().update(vec![()], false, |label| {
            *label = (!text.is_empty()).then_some(text)
        });
        // The control may have laid out before its label.
        if named {
            context.notify(cx);
        }
    }
}

/// The text that names the field's control. A press on it presses the control.
pub type FieldLabel = PartElement<LabelPart>;

impl FieldLabel {
    /// Makes a label. Its text names the control.
    #[expect(clippy::new_without_default, reason = "a part is always a child")]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

/// Names the control inside it, and passes it `disabled` and `invalid`.
#[derive(IntoElement)]
pub struct Field {
    id: ElementId,
    options: FieldOptions,
    host: Div,
    children: Vec<AnyElement>,
}

impl Field {
    /// Makes a field. GPUI tells fields apart by where they are written, so
    /// give each one an [`id`](Self::id) when one place makes several.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    pub fn new() -> Self {
        Self {
            id: ElementId::CodeLocation(*Location::caller()),
            options: FieldOptions::default(),
            host: div(),
            children: Vec::new(),
        }
    }

    /// Tells the field apart from others made in the same place.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    /// Disables the control.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.options.disabled = disabled;
        self
    }

    /// Says the control's value is invalid.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.options.invalid = invalid;
        self
    }
}

impl Styled for Field {
    fn style(&mut self) -> &mut StyleRefinement {
        self.host.style()
    }
}

impl InteractiveElement for Field {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.host.interactivity()
    }
}

impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Field {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let instance: Rc<Instance<FieldApi>> =
            use_instance(self.id.clone(), self.options, window, cx);
        Scope::current()
            .with(instance)
            .wrap(self.host.id(self.id).children(self.children))
    }
}
