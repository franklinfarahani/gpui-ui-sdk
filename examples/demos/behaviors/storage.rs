// Adapted from UI SDK's storage example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Render, Subscription, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldDescription, FieldLabel},
    input::Input,
    segmented_control::{SegmentedControl, SegmentedControlIndicator, SegmentedControlItem},
    storage::{ValueStorage, create_cookie_storage, create_local_storage, create_session_storage},
};

const LABELS: [&str; 3] = ["localStorage", "sessionStorage", "Cookie"];
const LIFETIMES: [&str; 3] = [
    "Stays until cleared, in the app's storage file.",
    "Stays while this app session is open.",
    "Stays a year in the app's storage file.",
];

struct Note {
    storage: [ValueStorage; 3],
    selected: usize,
    subscriptions: Vec<Subscription>,
}

impl Render for Note {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.subscriptions.is_empty() {
            let view = cx.weak_entity();
            self.subscriptions = self
                .storage
                .iter()
                .map(|storage| {
                    let view = view.clone();
                    storage.subscribe(
                        move |_, cx| {
                            let _ = view.update(cx, |_, cx| cx.notify());
                        },
                        cx,
                    )
                })
                .collect();
        }
        let app = cx.to_async();
        let choose = cx.weak_entity();
        let colors = styles::colors();
        let storage = self.storage[self.selected].clone();
        let clear = storage.clone();
        let note = storage.get(cx);
        let available = storage.available(cx);
        styles::stack()
            .child(
                SegmentedControl::new()
                    .aria_label("Keep the note in")
                    .value(Some(LABELS[self.selected]))
                    .on_value_change(move |next, _| {
                        let Some(index) = next.as_ref().and_then(|next| {
                            LABELS.iter().position(|label| *label == next.as_ref())
                        }) else {
                            return;
                        };
                        let choose = choose.clone();
                        app.spawn(async move |cx| {
                            let _ = choose.update(cx, |this, cx| {
                                this.selected = index;
                                cx.notify();
                            });
                        })
                        .detach();
                    })
                    .flex()
                    .flex_wrap()
                    .child(SegmentedControlIndicator::new())
                    .children(LABELS.map(|label| {
                        SegmentedControlItem::new(label)
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .px_1()
                            .text_xs()
                            .child(label)
                    })),
            )
            .child(
                Field::new()
                    .disabled(!available)
                    .child(FieldLabel::new().child("Note"))
                    .child(
                        Input::new()
                            .aria_label("Note")
                            .value(note.clone().unwrap_or_default())
                            .on_value_change(move |next, details, _, cx| {
                                if !storage.set(next.clone(), cx) {
                                    details.cancel();
                                }
                            })
                            .placeholder(if available {
                                "Type, then reload the page"
                            } else {
                                "Unavailable here"
                            })
                            .border_1()
                            .border_color(colors.line)
                            .px_2()
                            .py_1(),
                    )
                    .child(FieldDescription::new().child(if available {
                        LIFETIMES[self.selected]
                    } else {
                        "Storage is unavailable here."
                    })),
            )
            .child(
                div().debug_selector(|| "clear-storage-note".into()).child(
                    styles::button(Button::new(), false)
                        .w_full()
                        .child("Clear Note")
                        .disabled(note.is_none())
                        .on_click(move |_, _, cx| {
                            clear.remove(cx);
                        }),
                ),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Note {
        storage: [
            create_local_storage("ui-sdk-note"),
            create_session_storage("ui-sdk-note"),
            create_cookie_storage("ui-sdk-note", Default::default()),
        ],
        selected: 0,
        subscriptions: Vec::new(),
    })
}
