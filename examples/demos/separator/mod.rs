use crate::shared::styles;
use gpui::prelude::*;
use gpui_ui_sdk::separator::{Separator, SeparatorOrientation};

demos!(basic, decorative, list, menu, rtl, vertical);

fn line() -> Separator {
    Separator::new().w_full().h_px().bg(styles::colors().line)
}

fn vertical_line() -> Separator {
    Separator::new()
        .orientation(SeparatorOrientation::Vertical)
        .w_px()
        .bg(styles::colors().line)
}
