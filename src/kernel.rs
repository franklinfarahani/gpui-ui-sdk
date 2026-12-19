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
//!
//! Typed building blocks for stateful, renderer-independent GPUI primitives.

mod change;
mod controller;
mod history;
mod part;
mod primitive;
mod scope;
mod store;

pub use change::*;
pub use controller::*;
pub use history::*;
pub use part::*;
pub use primitive::*;
pub use scope::*;
pub use store::*;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
mod tests;
