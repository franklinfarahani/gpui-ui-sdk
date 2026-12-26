// Adapted from UI SDK’s Accordion rtl example (Apache-2.0).
use super::{Accordion, item};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Accordion::new()
        .default_value(["shipping"])
        .text_right()
        .w_full()
        .children([
            item(
                "shipping",
                "ما هي خيارات الشحن؟",
                "نقدم الشحن العادي والسريع والشحن في اليوم التالي.",
            ),
            item(
                "returns",
                "ما هي سياسة الإرجاع؟",
                "يمكنك إرجاع أي منتج غير مستخدم خلال ٣٠ يومًا.",
            ),
            item(
                "support",
                "كيف أتواصل مع الدعم؟",
                "راسلنا عبر البريد أو الدردشة، ونرد خلال ٢٤ ساعة.",
            ),
        ])
}
