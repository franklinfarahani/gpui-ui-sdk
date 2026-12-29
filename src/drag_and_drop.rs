#![doc(alias = "drag-and-drop")]
//! `foundation/drag-and-drop` uses [`DRAG_THRESHOLD`] to distinguish drags from clicks.
//! GPUI supplies frame-scoped mouse listeners and measured scroll handles.
//!
//! Native pointer dragging, scroll assistance, and draft-based item movement.
//!
//! Render the displayed order with stable keys. Register rows with
//! [`Reorder::bind`], or use [`Transfer::bind_list`] and [`Transfer::bind_item`]
//! to register transfer destinations and their items. Retain those subscriptions.
//! On a handle press, call [`Reorder::pointerdown`] or [`Transfer::pointerdown`]
//! and mount the returned binding's listener. It starts pickup at the drag
//! threshold, follows measured bounds through scrolling, and drops or cancels
//! on release or interruption. For a toolbar, call [`Reorder::grab`] or
//! [`Transfer::grab`] with the key and use the controller to move and finish.
//!
//! Run keyboard events through the item's controller while its handle has focus.
//! Pass unhandled keys to the view's focus navigation and keep the same item
//! and child focus handles when a move rearranges the list. For grids,
//! bind every cell so Up and Down follow the current first row after a resize.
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
