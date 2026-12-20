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

mod action;
mod attrs;
mod button_type;
mod change;
mod controlled_lists;
mod controller;
mod dev;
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
