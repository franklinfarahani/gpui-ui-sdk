#![doc(alias = "drag-and-drop")]
//! `foundation/drag-and-drop` — e.g. `is_drag(point(px(6.), px(0.)))`.
//! GPUI supplies frame-scoped mouse listeners and measured scroll handles.
//!
//! Native pointer dragging, scroll assistance, and draft-based item movement.
//!
//! Render a controller's displayed order using stable GPUI focus handles per
//! item. Install the drag listener once in the containing view, and use a
//! handle's press to record which item the threshold callback should pick up.
//! Add [`DragBinding::touch_handle`] to dedicated handles that should claim
//! native touch drags. Its press callback can decline to leave tapping and
//! scrolling to GPUI.
//! Feed measured bounds to the controller on each drag sample and after edge
//! scrolling. Handle release with a drop and cancellation with a rollback.
//! Run keyboard events through the item's controller while its handle has focus.
//! Pass unhandled keys to the view's focus navigation and keep the same item
//! and child focus handles when a move rearranges the list. For grids, use
//! [`reorder_grid_columns`] with the measured item tops to obtain the keyboard stride.
//! Call [`Reorder::focus_left_from`] when focus leaves the item that started the pickup.
//!
//! For an imperative move, pass the window and app after the destination.
//! A bound SDK row keeps focus on the same control or its replacement. For
//! a plain GPUI row, track the bound part's focus on the row and wrap its
//! SDK children with `part.clone().wrap(children)` using [`crate::parts::Provide`].
//! Give plain GPUI descendants stable handles. GPUI does not expose their order.
//!
//! A platform integration that grants pointer lock can get a
//! [`PointerLockInput`] from the binding during the drag. Use it to send
//! relative motion, releases handled by the platform, and lock loss.
//! [`AutoScroll::with_hit_path`] lets the scroller refresh its targets as the
//! window layout moves beneath a stationary pointer.

mod movement;
mod pointer;
mod scroll;

pub use movement::*;
pub use pointer::*;
pub use scroll::*;

mod gesture;
pub(crate) use gesture::{Gesture, can_start_or_recover_lost_release};
mod tree;
pub use tree::*;

pub(crate) mod binding;
pub use binding::DragScroll;
use binding::Targets;
