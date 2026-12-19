//! Upstream: `motion` in `@ui-sdk/core`, `packages/core/src/foundation/motion/index.ts`.
//!
//! ```
//! # use gpui_ui_sdk::motion::*;
//! let shown = rubber_band(120.0, 400.0);
//! ```
//!
//! Gesture physics and native GPUI interaction bindings.

pub mod gesture;
mod presence;
mod press;
mod sheet;
mod swipe;

pub use gesture::*;
pub use presence::*;
pub use press::*;
pub use sheet::*;
pub use swipe::*;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, LayoutId, Pixels, Window,
};

type PaintListener = Box<dyn FnOnce(Hitbox, &mut Window, &mut App)>;

struct Listen {
    child: AnyElement,
    listener: Option<PaintListener>,
}

impl Element for Listen {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.child.prepaint(window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(listener) = self.listener.take() {
            listener(hitbox.clone(), window, cx);
        }
        self.child.paint(window, cx);
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "motion")))]
mod tests;
