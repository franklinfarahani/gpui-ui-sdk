//! Upstream: `kernel` in `@ui-sdk/core`, `packages/core/src/foundation/kernel/index.ts`.
//!
//! Upstream `createController<CheckboxApi>()` is:
//!
//! ```
//! # use gpui_ui_sdk::{checkbox::CheckboxApi, kernel::*};
//! let controller = create_controller::<CheckboxApi>();
//! ```
//!
//! Forced adaptations:
//!
//! - `details.ts` maps reasons to DOM event types. [`ReasonVocabulary`]
//!   constructors take GPUI events, using [`InputEvent`] for mixed families.
//!   Rust cannot narrow a separate event field by checking a reason string.
//! - `input-source.ts` looks up callbacks by computed names. [`create_change`]
//!   takes typed field accessors and [`create_commit`] binds the callback,
//!   since Rust cannot index a struct with a runtime string.
//! - `action.ts` detects promises by their `then` method. [`PromiseLike`] and
//!   [`ActionResult`] distinguish a GPUI task from a popup result by type.
//! - `undo-stack.ts` accepts fixed settings or a getter via [`UndoOptions`].
//!   [`settle_draft`] uses the GPUI executor for the one-second timeout.
//! - `primitive-types.ts` and `primitive.ts` use associated types on
//!   [`Primitive`] and a [`SlotFactory`] because Rust has no mapped object
//!   types. [`define_primitive`] produces a reusable factory.
//! - `part.ts` keeps props by identity. [`commit`] publishes an [`Rc`](std::rc::Rc)
//!   on the part's persistent handle because GPUI rebuilds elements each frame.
//! - `live`, `direct` and `selects` limit which parts render → the root's view
//!   renders: GPUI renders whole views.
//! - React context → [`Scope`], set in all three element passes: lists build
//!   rows in the second pass.
//! - `itemKey` reads an object's `value` or `id` at runtime → [`item_key`]
//!   takes the default from [`ItemKey`]: Rust can't read a field a type
//!   doesn't declare. Upstream's `"[object Object]"` fallback has no
//!   counterpart.
//! - `css`, `openAttrs` and `checkedAttrs` → waived: GPUI has no style or data
//!   attributes, so a part's state reaches the app through `with_state`.
//!
//! Typed building blocks for stateful, renderer-independent GPUI primitives.
//!
//! A change with details from one channel cannot call a listener for another.
//!
//! ```compile_fail,E0631
//! # use gpui_ui_sdk::kernel::*;
//! enum OpenReason { TriggerPress }
//! enum ValueReason { Drag }
//! let open = create_change(Store::new(false, []), "open", |s| s, |s, next| *s = next);
//! open.request(true, EventDetails {
//!     reason: ValueReason::Drag,
//!     event: None,
//!     source: ChangeSource::Mouse,
//! }, |_: &bool, _: &mut ChangeDetails<OpenReason>| {});
//! ```
//!
//! Commit callbacks also preserve the field's value type.
//!
//! ```compile_fail,E0308
//! # use gpui_ui_sdk::kernel::*;
//! let mut commit = create_commit(|_: &u32, _: &CommitDetails<ChangeReason, InputEvent>| {});
//! commit(&true, ReasonVocabulary::drag(None));
//! ```
//!
//! The source is a classified interaction, with the originating event carried
//! in its own field.
//!
//! ```compile_fail,E0308
//! # use gpui_ui_sdk::kernel::*;
//! fn wrong_source(event: gpui::KeyDownEvent) -> EventDetails<ChangeReason, gpui::KeyDownEvent> {
//!     EventDetails {
//!         reason: ChangeReason::EscapeKey,
//!         event: Some(event.clone()),
//!         source: event,
//!     }
//! }
//! ```
//!
//! A primitive with no options takes `()` as its options.
//!
//! ```compile_fail,E0308
//! # use gpui_ui_sdk::kernel::*;
//! struct Counter;
//! impl Primitive for Counter {
//!     const NAME: &'static str = "counter";
//!     type Options = ();
//!     type State = usize;
//!     type Key = ();
//!     fn state(_: &()) -> usize { 0 }
//!     fn setup(_: &PrimitiveContext<Self>) -> Self { Self }
//! }
//! let _ = define_primitive::<Counter>().create("a", true);
//! ```
//!
//! Options for a primitive retain their declared fields when an owner updates them.
//!
//! ```compile_fail,E0063
//! # use gpui_ui_sdk::kernel::*;
//! struct ToggleOptions { default_pressed: bool, disabled: bool }
//! struct Toggle;
//! impl Primitive for Toggle {
//!     const NAME: &'static str = "toggle";
//!     type Options = ToggleOptions;
//!     type State = bool;
//!     type Key = ();
//!     fn state(options: &ToggleOptions) -> bool { options.default_pressed }
//!     fn setup(_: &PrimitiveContext<Self>) -> Self { Self }
//! }
//! let toggle = define_primitive::<Toggle>().create(
//!     "a", ToggleOptions { default_pressed: false, disabled: false },
//! );
//! toggle.set_options(ToggleOptions { default_pressed: true });
//! ```
//!
//! Slot roles and keyboard listeners use GPUI's types.
//!
//! ```compile_fail,E0308
//! # use gpui_ui_sdk::kernel::*;
//! fn misspelled<P: Primitive>(slot: SlotDefinition<P, (), ()>) {
//!     let _ = slot.role("lisbox");
//! }
//! ```
//!
//! A role derived from part state also has to be a GPUI role.
//!
//! ```compile_fail,E0308
//! # use gpui_ui_sdk::kernel::*;
//! fn dynamic<P: Primitive<State = bool>>() {
//!     let _ = SlotDefinition::new("status", |_, _: &PartContext<P, ()>| ())
//!         .attrs(|active, _| Attrs {
//!             role: Some(if *active { gpui::accesskit::Role::Group } else { "separator" }),
//!             ..Attrs::default()
//!         });
//! }
//! ```
//!
//! ```compile_fail,E0631
//! # use gpui_ui_sdk::kernel::*;
//! fn wrong_handler<P: Primitive>(slot: SlotDefinition<P, (), ()>) {
//!     let _ = slot
//!         .role(gpui::accesskit::Role::ListBox)
//!         .on_key_down(|_, _: &gpui::MouseDownEvent, _, _| {});
//! }
//! ```

mod action;
mod attrs;
mod button_type;
mod change;
mod controlled_lists;
mod controller;
pub(crate) mod dev;
mod dismiss;
mod history;
mod item_key;
mod keep;
mod modality;
mod part;
mod primitive;
mod primitive_types;
mod scope;
mod selects;
mod store;
mod watchers;

pub use action::*;
pub use attrs::*;
pub use button_type::*;
pub use change::*;
pub use controlled_lists::*;
pub use controller::*;
pub use dev::*;
pub use dismiss::*;
pub use history::*;
pub use item_key::*;
pub use keep::*;
pub use modality::*;
pub use part::*;
pub use primitive::*;
pub use primitive_types::*;
pub use scope::*;
pub use selects::*;
pub use store::*;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
mod tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
mod primitive_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
mod selects_cases;
