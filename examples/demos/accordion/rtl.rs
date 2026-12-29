// Adapted from UI SDK’s Accordion rtl example (Apache-2.0).
use super::{AccordionHeader, AccordionPanel, frame, labeled_trigger, panel_content, root, row};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    frame().child(
        root().default_value(["shipping"]).text_right().children(
            [
                (
                    "shipping",
                    "ما هي خيارات الشحن؟",
                    "نقدم الشحن العادي والسريع والشحن في اليوم التالي.",
                ),
                (
                    "returns",
                    "ما هي سياسة الإرجاع؟",
                    "يمكنك إرجاع أي منتج غير مستخدم خلال ٣٠ يومًا.",
                ),
                (
                    "support",
                    "كيف أتواصل مع الدعم؟",
                    "راسلنا عبر البريد أو الدردشة، ونرد خلال ٢٤ ساعة.",
                ),
            ]
            .map(|(key, label, text)| {
                row(key)
                    .child(AccordionHeader::new().child(labeled_trigger(label, label, true)))
                    .child(AccordionPanel::new().child(panel_content(text, true)))
            }),
        ),
    )
}
