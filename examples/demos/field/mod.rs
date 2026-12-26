use crate::shared::styles;
use gpui::{prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldDescription, FieldLabel},
    input::Input,
};

demos!(field_set, field_set_rtl, input, rtl, validation);

fn text_field(key: &'static str, label: &'static str, input: Input) -> Field {
    let colors = styles::colors();
    Field::new()
        .id(key)
        .name(key)
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .max_w(px(330.))
        .child(FieldLabel::new().child(label))
        .child(
            input
                .p_2()
                .border_1()
                .border_color(colors.line)
                .rounded_md(),
        )
}

fn contact(rtl: bool) -> impl IntoElement {
    use gpui_ui_sdk::field::{FieldSet, FieldSetLegend};
    let legend = if rtl {
        "معلومات الاتصال"
    } else {
        "Contact information"
    };
    let name = if rtl { "الاسم" } else { "Name" };
    let email = if rtl {
        "البريد الإلكتروني"
    } else {
        "Email"
    };
    FieldSet::new()
        .flex()
        .flex_col()
        .gap_3()
        .when(rtl, |group| group.text_right())
        .child(
            FieldSetLegend::new()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(legend),
        )
        .child(text_field("name", name, Input::new()))
        .child(text_field("email", email, Input::new()))
}
