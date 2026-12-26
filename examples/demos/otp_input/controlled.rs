use super::*;
use gpui::{App, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let value = window
        .use_state(cx, |_, _| {
            std::rc::Rc::new(std::cell::RefCell::new(gpui::SharedString::default()))
        })
        .read(cx)
        .clone();
    let current = value.borrow().clone();
    field("One-time password").child(code(
        OtpInput::new()
            .value(current)
            .on_value_change(move |next, details| {
                value.replace(next.clone());
                crate::shared::log(format!(
                    "{} ({})",
                    if next.is_empty() {
                        "Empty"
                    } else {
                        next.as_ref()
                    },
                    reason(details.reason)
                ));
            }),
        6,
        6,
    ))
}
