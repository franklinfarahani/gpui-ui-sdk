use super::horizontal;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::slider::Slider;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div().w_full().max_w(px(320.)).child(horizontal(
        div().flex().flex_row_reverse().child("نطاق السعر"),
        Slider::new()
            .default_value([20., 60.])
            .locale("ar-EG")
            .aria_label("نطاق السعر")
            .rtl(true),
        &["الحد الأدنى", "الحد الأقصى"],
    ))
}

#[cfg(test)]
mod tests {
    use crate::tests::{focused, mount, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn arabic_price_range_uses_rtl_keys_and_localized_thumb_values(cx: &mut TestAppContext) {
        let view = mount("slider/rtl", cx);
        press("tab left", view);
        let minimum = focused(view);
        assert_eq!(minimum["label"], "الحد الأدنى");
        assert_eq!(minimum["numeric_value"], 21.);
        assert_eq!(minimum["value"], "٢١");

        press("tab right", view);
        let maximum = focused(view);
        assert_eq!(maximum["label"], "الحد الأقصى");
        assert_eq!(maximum["numeric_value"], 59.);
        assert_eq!(maximum["value"], "٥٩");
    }
}
