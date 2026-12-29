//! Upstream `foundation/kernel/primitive-types.ts`. For example, `schema_of(&define_primitive::<P>())`.
//! Rust resolves options through associated types and erases only the heterogeneous slot registry.

use super::{Attrs, Primitive, PrimitiveInstance, SlotDefinition, connect_controller};
use gpui::SharedString;
use std::{any::Any, cell::OnceCell, collections::BTreeMap, marker::PhantomData, rc::Rc};

/// A slot name in a primitive's declaration.
pub type SlotName = &'static str;
/// A named upstream type, unchanged.
pub type Named<T> = T;
/// The options accepted by the primitive, separate from its instance id.
pub type OptionsOf<P> = <P as Primitive>::Options;
/// The type information carried by an instance without storing dummy values.
pub type TypesOf<P> = PhantomData<P>;
/// The props accepted by a declared slot.
pub type SlotProps<S> = <S as SlotTypes>::Props;
/// Props of a primitive's slot.
pub type PropsOf<S> = SlotProps<S>;
/// The public state projected by a slot.
pub type StateOf<S> = <S as SlotTypes>::State;
/// The two output types inferred from a slot declaration.
#[diagnostic::on_unimplemented(
    message = "use a SlotDefinition to infer the slot's props and public state"
)]
pub trait SlotTypes {
    /// Input props.
    type Props;
    /// Public state.
    type State;
}
impl<P: Primitive, Props, V> SlotTypes for SlotDefinition<P, Props, V> {
    type Props = Props;
    type State = V;
}
/// Attributes transformed by a renderer for a slot.
pub type PartAttributes = fn(SlotName, &Attrs) -> Attrs;

/// Common props supplied by the adapter.
#[derive(Clone, Debug, Default)]
pub struct BaseSlotProps {
    /// An explicit identity wins over the slot value.
    pub id: Option<SharedString>,
}

/// Options shared by all primitive schemas.
#[derive(Clone, Copy, Debug, Default)]
pub struct PrimitiveOptions {
    /// Enable diagnostic output.
    pub debug: bool,
}

/// The kind of a property in a schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKind {
    /// Text.
    String,
    /// Numeric value.
    Number,
    /// Boolean flag.
    Boolean,
    /// List of values.
    List,
    /// Application value.
    Value,
    /// Notification callback.
    Callback,
    /// Action callback.
    Action,
    /// Element identifier.
    Id,
    /// Key of an item.
    Key,
}

/// A simple kind, a renamed attribute or a custom reader.
#[derive(Debug, Clone)]
pub enum PropSpec {
    /// A property with its own name.
    Kind(PropKind),
    /// A property read from a different attribute.
    From {
        /// How the attribute is interpreted.
        kind: PropKind,
        /// Attribute name.
        from: &'static str,
        /// Whether a value is required.
        required: bool,
    },
    /// Custom conversion from an optional attribute.
    Parse(fn(Option<&str>) -> Box<dyn Any>),
}
impl From<PropKind> for PropSpec {
    fn from(kind: PropKind) -> Self {
        Self::Kind(kind)
    }
}

/// A schema for the properties of one options or slot type.
#[derive(Debug, Clone, Default)]
pub struct PropSchema {
    /// Optional identifier declaration.
    pub id: Option<PropSpec>,
    /// Other named properties.
    pub fields: BTreeMap<&'static str, PropSpec>,
}
impl PropSchema {
    /// Declares a property.
    #[must_use]
    pub fn with(mut self, name: &'static str, spec: impl Into<PropSpec>) -> Self {
        if name == "id" {
            self.id = Some(spec.into());
        } else {
            self.fields.insert(name, spec.into());
        }
        self
    }
}

/// The options and per-slot schemas exposed to adapters.
#[derive(Debug, Clone, Default)]
pub struct PrimitiveSchema {
    /// Root options, including debug.
    pub options: PropSchema,
    /// One entry per declared slot, including those without props.
    pub slots: BTreeMap<SlotName, PropSchema>,
}

/// A heterogeneous collection of slot definitions for one API.
pub struct SlotFactory<P: Primitive> {
    definitions: BTreeMap<SlotName, (Rc<dyn Any>, PropSchema, bool)>,
    marker: PhantomData<P>,
}
impl<P: Primitive> std::fmt::Debug for SlotFactory<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.definitions.keys()).finish()
    }
}
impl<P: Primitive> Default for SlotFactory<P> {
    fn default() -> Self {
        Self {
            definitions: BTreeMap::new(),
            marker: PhantomData,
        }
    }
}
impl<P: Primitive> SlotFactory<P> {
    /// Registers a typed slot, retaining its schema for reflection.
    #[must_use]
    pub fn slot<Props: 'static, V: 'static>(mut self, slot: SlotDefinition<P, Props, V>) -> Self {
        #[cfg(debug_assertions)]
        slot.check_declaration();
        let schema = slot.schema.clone();
        let asleep = slot.asleep.is_some();
        self.definitions
            .insert(slot.name(), (Rc::new(slot), schema, asleep));
        self
    }

    pub(super) fn contains(&self, name: SlotName) -> bool {
        self.definitions.contains_key(name)
    }

    pub(super) fn get<Props: 'static, V: 'static>(
        &self,
        name: SlotName,
    ) -> Option<Rc<SlotDefinition<P, Props, V>>> {
        self.definitions.get(name)?.0.clone().downcast().ok()
    }
    pub(super) fn needs_api(&self) -> bool {
        self.definitions.values().any(|(_, _, asleep)| !asleep)
    }
}

/// A group of additional slots and an optional API extension, installed once per instance.
#[derive(Debug)]
pub struct Feature<P: Primitive> {
    /// Slots supplied by this feature.
    pub slots: SlotFactory<P>,
    /// Installs hooks on the instance's API.
    pub extend: Option<fn(&P)>,
}

/// Type information for a primitive with generic arguments T and U.
/// Rust carries the substitutions in the type itself.
#[derive(Debug, Default)]
pub struct PrimitiveGeneric<T, U, Options, State, Props, Defaults = ()> {
    /// First argument.
    #[doc(alias = "T")]
    pub t: PhantomData<T>,
    /// Second argument.
    #[doc(alias = "U")]
    pub u: PhantomData<U>,
    /// Default arguments.
    pub defaults: PhantomData<Defaults>,
    /// Options after substitution.
    pub options: PhantomData<Options>,
    /// Public states after substitution.
    pub state: PhantomData<State>,
    /// Slot props after substitution.
    pub props: PhantomData<Props>,
}

/// A primitive factory with its generic declaration.
pub type WithGeneric<P, G> = WithFeatures<P, G>;

/// A primitive factory with a typed slot registry.
#[derive(Debug)]
pub struct WithFeatures<P: Primitive, G = ()> {
    /// Declared options.
    pub options: PropSchema,
    /// Declared slots.
    pub slots: Rc<SlotFactory<P>>,
    /// Compile-time generic declaration.
    pub generic: PhantomData<G>,
    schema: OnceCell<PrimitiveSchema>,
    pub(super) watchers: Rc<super::watchers::Watchers<P>>,
}

/// Collects the declarations of a primitive once for reuse across instances.
#[must_use]
#[doc(alias = "definePrimitive")]
pub fn define_primitive<P: Primitive>() -> WithFeatures<P> {
    WithFeatures {
        options: P::options(),
        slots: Rc::new(P::slots()),
        generic: PhantomData,
        schema: OnceCell::new(),
        watchers: Rc::default(),
    }
}

impl<P: Primitive> gpui::Global for WithFeatures<P> {}

impl<P: Primitive> Default for WithFeatures<P> {
    fn default() -> Self {
        define_primitive::<P>()
    }
}

impl<P: Primitive, G> WithFeatures<P, G> {
    /// Associates the factory with a [`PrimitiveGeneric`] declaration.
    /// Give the result a [`WithGeneric`] type to infer the declaration's arguments.
    ///
    /// ```compile_fail,E0308
    /// # use gpui_ui_sdk::kernel::{Primitive, WithFeatures, WithGeneric};
    /// fn invalid<P: Primitive>(factory: WithFeatures<P>) -> WithGeneric<P, String> {
    ///     factory.with_generic()
    /// }
    /// ```
    #[must_use]
    pub fn with_generic<T, U, Options, State, Props, Defaults>(
        self,
    ) -> WithGeneric<P, PrimitiveGeneric<T, U, Options, State, Props, Defaults>> {
        WithFeatures {
            options: self.options,
            slots: self.slots,
            generic: PhantomData,
            schema: self.schema,
            watchers: self.watchers,
        }
    }

    /// Creates an instance with a stable id independent of later options.
    #[must_use]
    pub fn create(
        &self,
        id: impl Into<SharedString>,
        options: P::Options,
    ) -> Rc<PrimitiveInstance<P>> {
        super::keep::with_lifecycle(|lifecycle| {
            let instance = Rc::new(PrimitiveInstance::make(
                id.into(),
                options,
                self.slots.clone(),
                lifecycle,
            ));
            connect_controller(&instance, P::controller);
            self.watchers.watch_while_kept(&instance);
            instance
        })
    }
}

/// Reads a primitive's schemas, including the default debug option.
#[must_use]
#[doc(alias = "schemaOf")]
pub fn schema_of<P: Primitive, G>(primitive: &WithFeatures<P, G>) -> &PrimitiveSchema {
    primitive.schema.get_or_init(|| {
        let mut options = primitive.options.clone();
        options
            .fields
            .entry("debug")
            .or_insert(PropKind::Boolean.into());
        PrimitiveSchema {
            options,
            slots: primitive
                .slots
                .definitions
                .iter()
                .map(|(&name, (_, props, _))| (name, props.clone()))
                .collect(),
        }
    })
}
