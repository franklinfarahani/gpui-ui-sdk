//! Action results from `foundation/kernel/action.ts`.
//!
//! ```
//! # use gpui_ui_sdk::kernel::{is_promise, CANCELED_ACTION};
//! assert!(!is_promise(&CANCELED_ACTION));
//! ```
//!
//! Rust identifies pending work by its return type. A popup's result
//! receiver is distinct from a GPUI task, so it needs no runtime marker.

use super::ChangeSource;
use gpui::{SharedString, Task};
use std::{future::Future, pin::Pin, time::Duration};

pub(crate) const DEFAULT_PENDING_ANNOUNCEMENT: &str = "Loading";
pub(crate) const PENDING_ANNOUNCE_DELAY: Duration = Duration::from_secs(1);

/// How the user invoked an action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActionDetails {
    /// The initiating interaction.
    pub source: ChangeSource,
}

/// The unique return value for a canceled action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CanceledAction(());

/// Return this from an action to skip completion and pending state.
#[doc(alias = "canceledAction")]
pub const CANCELED_ACTION: CanceledAction = CanceledAction(());

pub(crate) type Pending = Pin<Box<dyn Future<Output = Result<(), SharedString>>>>;

/// A synchronous, canceled or asynchronous action result.
#[diagnostic::on_unimplemented(
    message = "an action can't return `{Self}`",
    note = "return `()`, `CANCELED_ACTION`, a popup result, or a `Task<Result<(), E>>` whose error displays"
)]
pub trait ActionResult: PromiseLike {
    #[doc(hidden)]
    fn into_pending(self) -> Result<Option<Pending>, CanceledAction>;
}

/// Classifies return types without starting or consuming a task.
#[diagnostic::on_unimplemented(
    message = "the kernel cannot classify `{Self}` as an action result",
    note = "use a GPUI task for asynchronous work, or implement PromiseLike for a synchronous result"
)]
pub trait PromiseLike {
    /// True for asynchronous work that the caller should await.
    const IS_PROMISE: bool = false;
}

impl<T> PromiseLike for Task<T> {
    const IS_PROMISE: bool = true;
}

impl PromiseLike for () {}
impl PromiseLike for CanceledAction {}

/// Whether an action's result keeps its control pending until it settles.
#[doc(alias = "isPromise")]
#[must_use]
pub fn is_promise<R: PromiseLike>(_: &R) -> bool {
    R::IS_PROMISE
}

impl ActionResult for () {
    fn into_pending(self) -> Result<Option<Pending>, CanceledAction> {
        Ok(None)
    }
}

impl ActionResult for CanceledAction {
    fn into_pending(self) -> Result<Option<Pending>, CanceledAction> {
        Err(self)
    }
}

impl<E: std::fmt::Display + 'static> ActionResult for Task<Result<(), E>> {
    fn into_pending(self) -> Result<Option<Pending>, CanceledAction> {
        Ok(Some(Box::pin(async move {
            self.await.map_err(|error| error.to_string().into())
        })))
    }
}
