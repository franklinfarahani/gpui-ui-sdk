//! Upstream `components/separator/separator.ts`. Use `Separator::new().decorative(true)`.
//! GPUI calls the accessible separator role a splitter. Apps draw the line.
use crate::{
    kernel::{
        Attrs, Primitive, PrimitiveContext, PropKind, PropSchema, SlotDefinition, SlotFactory,
        StatePatch,
    },
    parts::{PartSpec, Root, RootPart},
};
use gpui::{Orientation, Role};

/// Direction of the dividing line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeparatorOrientation {
    /// Across the content.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Between columns.
    #[doc(alias = "vertical")]
    Vertical,
}
/// Settings for a separator.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeparatorOptions {
    /// Direction of the line.
    pub orientation: SeparatorOrientation,
    /// Omit separator semantics.
    pub decorative: bool,
    /// Enable primitive diagnostics.
    pub debug: bool,
}
/// State for styling a separator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeparatorState {
    /// Direction of the line.
    pub orientation: SeparatorOrientation,
}
/// Core separator and its root definition.
#[derive(Debug)]
pub struct SeparatorPrimitive;
impl SeparatorPrimitive {
    /// The primitive's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("orientation", PropKind::String)
            .with("decorative", PropKind::Boolean)
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(Self::slot())
    }
}
impl Primitive for SeparatorPrimitive {
    const NAME: &'static str = "separator";
    type Options = SeparatorOptions;
    type State = SeparatorOptions;
    type Key = ();
    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn state(o: &SeparatorOptions) -> SeparatorOptions {
        *o
    }
    fn project(o: &SeparatorOptions, _: &SeparatorOptions) -> StatePatch<SeparatorOptions, ()> {
        let mut patch = StatePatch::default();
        patch.set((), |s: &mut SeparatorOptions| s, *o);
        patch
    }
    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }
    fn sync(&self, _: &SeparatorOptions, c: &PrimitiveContext<Self>) {
        c.store().update(vec![()], false, |s| *s = *c.options());
    }
}
impl PartSpec for SeparatorPrimitive {
    type Primitive = Self;
    type Props = ();
    type State = SeparatorState;
    fn slot() -> SlotDefinition<Self, (), SeparatorState> {
        SlotDefinition::<Self, (), _>::new("root", |s, _| SeparatorState {
            orientation: s.orientation,
        })
        .attrs(|s, _| Attrs {
            role: (!s.decorative).then_some(Role::Splitter),
            orientation: (!s.decorative).then_some(match s.orientation {
                SeparatorOrientation::Horizontal => Orientation::Horizontal,
                SeparatorOrientation::Vertical => Orientation::Vertical,
            }),
            ..Default::default()
        })
    }
}
impl RootPart for SeparatorPrimitive {}
/// The unstyled separator root.
pub type Separator = Root<SeparatorPrimitive>;
impl Separator {
    /// Creates a horizontal separator.
    #[must_use]
    #[track_caller]
    #[expect(
        clippy::new_without_default,
        reason = "the caller's location identifies the part"
    )]
    pub fn new() -> Self {
        Self::make(Default::default())
    }
    /// Enables diagnostics for this root.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.debug = debug)
    }

    /// Sets the line direction.
    #[must_use]
    pub fn orientation(self, orientation: SeparatorOrientation) -> Self {
        self.set(|o| o.orientation = orientation)
    }
    /// Hides its meaning from accessibility tools.
    #[must_use]
    pub fn decorative(self, decorative: bool) -> Self {
        self.set(|o| o.decorative = decorative)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "separator")))]
mod tests {
    use super::*;
    use crate::kernel::{BaseSlotProps, define_primitive, part_attrs, part_state};
    use std::rc::Rc;
    #[gpui::test]
    fn decorative_separators_only_keep_their_visual_orientation(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let instance = define_primitive::<SeparatorPrimitive>().create("s", Default::default());
            let root = instance
                .part::<_, SeparatorState>("root", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            assert_eq!(part_attrs(&root).role, Some(Role::Splitter));
            assert_eq!(part_attrs(&root).orientation, Some(Orientation::Horizontal));
            instance.set_options(SeparatorOptions {
                orientation: SeparatorOrientation::Vertical,
                decorative: true,
                debug: false,
            });
            assert_eq!(part_attrs(&root).role, None);
            assert_eq!(part_attrs(&root).orientation, None);
            assert_eq!(
                part_state(&root).orientation,
                SeparatorOrientation::Vertical
            );
        });
    }
}
