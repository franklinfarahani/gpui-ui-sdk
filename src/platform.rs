//! Upstream: `platform` in `@ui-sdk/core`, `packages/core/src/foundation/platform/index.ts`.
//!
//! Upstream `formatShortcut("mod+k", true)` is:
//!
//! ```
//! # use gpui_ui_sdk::platform::*;
//! let label = format_shortcut("mod+k", ShortcutPlatform::Apple);
//! ```
//!
//! Forced adaptations:
//!
//! - `position(anchor, el, options, onAnchorHidden)` returns a cleanup →
//!   [`position`] returns the element that draws `el` above everything, built
//!   from its [`PopupGeometry`]; leaving it out of the tree is the cleanup.
//!   GPUI rebuilds elements every frame, so options are values, not getters.
//! - `data-side`, `data-align` and the CSS variables `position` writes →
//!   [`PopupGeometry`] and [`ArrowPlacement`]: no CSS.
//! - An element `Anchor` → a part's handle, [`Anchor::Element`]. A CSS selector
//!   as `PositionProps::anchor` has no counterpart: GPUI has no selectors.
//! - The element's computed `direction` → [`PositionOptions::rtl`]: GPUI has
//!   no inherited direction.
//! - `bindViewport(el, { onChange })` → [`bind_viewport`] reports the window to
//!   `on_change` until its subscription drops; there is no element to write CSS
//!   variables on. GPUI has no visual viewport or on-screen keyboard, so a host
//!   that has them reports them through [`VisualViewport`].
//! - `bindAvoidKeyboard(el)` → [`bind_avoid_keyboard`] wraps the element and
//!   takes the [`ViewportState`] to avoid, since GPUI has none to follow.
//! - Live regions appended to `document.body` → the element
//!   [`prepare_announcements`] returns, which a window renders once; GPUI
//!   can't add nodes outside the tree an app renders. The `doc` option becomes
//!   [`AnnounceOptions::window`], with the active window as the default.
//! - `bindLayer(el, options)` returns a cleanup → [`bind_layer`] wraps the
//!   element in [`BindLayerOptions`]; it's a layer while it renders.
//!   `onDismiss` receives a typed key or pointer event when there is one.
//!   Window deactivation has no input event. `contains` takes a point because
//!   GPUI does not expose a DOM target. [`bind_persistent_layer`] also wraps its element.
//! - The module-level platform override → [`set_platform`], [`is_apple`] and
//!   [`initial_apple`] take the app, which holds it.
//! - Not ported, since GPUI has no counterpart: `isRTL` (no computed
//!   direction), `PortalProps`, `portalTarget` and `renderedAt` (no portals:
//!   popups draw with `deferred`), `writeStyle` (no CSS).
//!
//! Native keyboard, locale, input and appearance services.

mod announce;
mod control_target;
mod layers;
mod position;
mod shortcuts;
mod viewport;

pub use announce::*;
pub(crate) use control_target::*;
pub use layers::*;
pub use position::*;
pub use shortcuts::*;
pub use viewport::*;
