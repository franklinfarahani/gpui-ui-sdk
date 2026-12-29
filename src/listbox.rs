//! Upstream: `listbox` in `@ui-sdk/core`,
//! `packages/core/src/components/listbox/listbox-root.ts`.
//!
//! Compose the unstyled root and its item parts.
//!
//! ```
//! use gpui::ParentElement as _;
//! use gpui_ui_sdk::listbox::{Listbox, ListboxItem, ListboxOptions};
//! let list = Listbox::with_options(ListboxOptions::default())
//!     .aria_label("Fruit")
//!     .child(ListboxItem::new("apple").child("Apple"));
//! ```
//!
//! Use a native GPUI scroll handle for keep-in-view behavior. The native
//! Form receives selected values directly, so no browser input is needed.

mod root;
pub use crate::lists::{ListData, ListGroup, ListHighlightDetails, ListItem, ListSeparator};
pub use root::*;
