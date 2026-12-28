use super::styles;
use gpui::{Bounds, Div, Pixels, Window, div, prelude::*, px};
use std::{cell::Cell, rc::Rc};

// The popover follows the field even when the demo frame is narrower than 20rem.
#[derive(Clone, Default)]
pub(crate) struct SearchPopup(Rc<Cell<Option<(Pixels, Pixels)>>>);

impl SearchPopup {
    pub(crate) fn measure(&self, field: &Bounds<Pixels>, window: &Window) {
        self.measure_with_clearance(field, window, px(12.));
    }

    pub(crate) fn measure_with_clearance(
        &self,
        field: &Bounds<Pixels>,
        window: &Window,
        clearance: Pixels,
    ) {
        let below = window.viewport_size().height - field.bottom();
        let available = below.max(field.top()) - clearance;
        self.0
            .set(Some((field.size.width, available.clamp(px(40.), px(288.)))));
    }

    pub(crate) fn content(&self) -> Div {
        let (width, height) = self.0.get().unwrap_or((px(320.), px(180.)));
        div()
            .w(width)
            .max_h(height)
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(styles::colors().input_edge)
            .bg(styles::colors().paper)
    }
}
