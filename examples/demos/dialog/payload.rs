use super::{Parts, actions, button};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{button::Button, dialog::*, popups::PopupOpenOptions};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
struct Invoice {
    id: &'static str,
    customer: &'static str,
    amount: &'static str,
    paid: bool,
}

const INVOICES: [Invoice; 3] = [
    Invoice {
        id: "INV-001",
        customer: "Acme",
        amount: "$250.00",
        paid: true,
    },
    Invoice {
        id: "INV-002",
        customer: "Globex",
        amount: "$150.00",
        paid: false,
    },
    Invoice {
        id: "INV-003",
        customer: "Initech",
        amount: "$350.00",
        paid: false,
    },
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let (parts, focus) = window
        .use_state(cx, |window, cx| {
            let options = DialogOptions {
                controller: Some(create_dialog_controller::<Invoice, String>()),
                on_open_change: Some(Rc::new(|open, details| {
                    if !open && details.return_value.as_deref() == Some("send") {
                        log("Reminder sent");
                    }
                })),
                ..Default::default()
            };
            (
                Rc::new(Parts::new(options, window, cx)),
                INVOICES.map(|_| cx.focus_handle().tab_stop(true)),
            )
        })
        .read(cx)
        .clone();
    let controller = parts.root.api().clone();
    let from_code = styles::button(Button::new().id("open").child("Open from Code"), false)
        .on_click(move |_, window, cx| {
            let closed = controller.open(
                PopupOpenOptions {
                    payload: Some(INVOICES[2]),
                    ..Default::default()
                },
                window,
                cx,
            );
            window
                .spawn(cx, async move |_| {
                    let result = closed.await;
                    if result.return_value.as_deref() == Some("send") {
                        log("Reminder sent from code");
                    } else {
                        log(format!("Closed ({})", gpui_ui_sdk::kernel::ChangeReason::from(result.reason).as_str()));
                    }
                })
                .detach();
        });
    let rows = INVOICES
        .into_iter()
        .zip(focus)
        .map(|(invoice, focus)| {
            let trigger = DialogTrigger::bind(
                &parts.root,
                invoice.id.into(),
                focus,
                DialogTriggerProps {
                    label: Some(format!("Remind {}", invoice.customer).into()),
                    disabled: invoice.paid,
                    payload: Some(invoice),
                    ..Default::default()
                },
                window,
                cx,
                |_| button("Remind", false).when(invoice.paid, |el| el.opacity(0.5)),
            );
            div()
                .flex()
                .justify_between()
                .items_center()
                .gap_2()
                .py_1()
                .child(invoice.customer)
                .child(div().text_xs().child(format!(
                    "{} · {}",
                    invoice.amount,
                    if invoice.paid { "Paid" } else { "Due" }
                )))
                .child(trigger)
        })
        .collect::<Vec<_>>();
    let content = parts.surface(Default::default(), window, cx, |state, _, _| {
        let invoice = state.payload.unwrap_or(INVOICES[2]);
        parts
            .shell(
                format!("Remind {}", invoice.customer),
                format!(
                    "{} for {} is due. We'll email the billing contact.",
                    invoice.id, invoice.amount
                ),
            )
            .child(
                actions()
                    .child(parts.close("Cancel", false, None))
                    .child(parts.close("Send reminder", true, Some("send"))),
            )
    });
    div()
        .w(px(310.))
        .flex()
        .flex_col()
        .items_start()
        .gap_3()
        .child(from_code)
        .child(div().w_full().children(rows))
        .children(parts.backdrop())
        .children(content)
}
