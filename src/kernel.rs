//! Upstream: `kernel` in `@ui-sdk/core`, `packages/core/src/foundation/kernel/index.ts`.
//!
//! Upstream `createController<CheckboxApi>()` is:
//!
//! ```
//! # use gpui_ui_sdk::{checkbox::CheckboxApi, kernel::*};
//! let controller = Controller::<CheckboxApi>::new();
//! ```
//!
//! Forced adaptations:
//!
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

mod attrs;
mod button_type;
mod change;
mod controller;
mod history;
mod item_key;
mod part;
mod primitive;
mod scope;
mod store;

pub use attrs::*;
pub use button_type::*;
pub use change::*;
pub use controller::*;
pub use history::*;
pub use item_key::*;
pub use part::*;
pub use primitive::*;
pub use scope::*;
pub use store::*;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
mod tests;
