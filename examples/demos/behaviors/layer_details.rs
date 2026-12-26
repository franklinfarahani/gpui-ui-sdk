// Adapted from UI SDK's order details layer example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    platform::{BindLayerOptions, bind_layer},
};

struct Order {
    id: &'static str,
    customer: &'static str,
    placed: &'static str,
    status: &'static str,
    items: &'static [(&'static str, u32)],
}

const ORDERS: [Order; 6] = [
    Order {
        id: "1048",
        customer: "Maya",
        placed: "Today at 9:41",
        status: "Paid",
        items: &[("Linen shirt", 48), ("Canvas tote", 24)],
    },
    Order {
        id: "1047",
        customer: "Leo",
        placed: "Today at 8:15",
        status: "Paid",
        items: &[("Rain jacket", 96), ("Wool beanie", 22)],
    },
    Order {
        id: "1046",
        customer: "Priya",
        placed: "Yesterday at 17:02",
        status: "Shipped",
        items: &[("Desk lamp", 64)],
    },
    Order {
        id: "1045",
        customer: "Sam",
        placed: "Yesterday at 11:30",
        status: "Shipped",
        items: &[
            ("Ceramic mug", 18),
            ("Pour-over set", 42),
            ("Coffee beans", 16),
        ],
    },
    Order {
        id: "1044",
        customer: "Ada",
        placed: "Monday at 14:20",
        status: "Refunded",
        items: &[("Running shoes", 120)],
    },
    Order {
        id: "1043",
        customer: "Noah",
        placed: "Monday at 10:05",
        status: "Shipped",
        items: &[("Notebook", 12), ("Fountain pen", 36)],
    },
];

struct OrderList {
    open: Option<usize>,
    shipped: [bool; ORDERS.len()],
    focus: [FocusHandle; ORDERS.len()],
    close: FocusHandle,
}

impl OrderList {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(order) = self.open.take() {
            self.focus[order].focus(window, cx);
            cx.notify();
        }
    }

    fn status(&self, index: usize) -> &'static str {
        if self.shipped[index] {
            "Shipped"
        } else {
            ORDERS[index].status
        }
    }
}

impl Render for OrderList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let root = cx.weak_entity();
        let close = root.clone();
        let panel = self.open.map(|index| {
            let order = &ORDERS[index];
            let ship = root.clone();
            let on_dismiss = close.clone();
            let mut options = BindLayerOptions::new(move |_, _, window, cx| {
                let _ = on_dismiss.update(cx, |this, cx| this.close(window, cx));
            });
            options.top_layer = true;
            bind_layer(
                styles::stack()
                    .id("order-details")
                    .debug_selector(|| "order-details".to_string())
                    .role(gpui::Role::Dialog)
                    .occlude()
                    .aria_label(format!("Order #{}, {}", order.id, self.status(index)))
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .p_2()
                    .bg(colors.paper)
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .child(
                        div()
                            .id("close-order")
                            .track_focus(&self.close)
                            .tab_stop(true)
                            .role(gpui::Role::Button)
                            .aria_label("Close")
                            .child("Close")
                            .on_click(move |_, window, cx| {
                                let _ = close.update(cx, |this, cx| this.close(window, cx));
                            }),
                    )
                    .child(format!("Order #{}", order.id))
                    .child(format!("{} · {}", order.customer, order.placed))
                    .child(self.status(index))
                    .children(
                        order
                            .items
                            .iter()
                            .map(|(item, price)| format!("{item} · ${price}")),
                    )
                    .child(format!(
                        "Total: ${}",
                        order.items.iter().map(|(_, price)| price).sum::<u32>()
                    ))
                    .child(
                        div().debug_selector(|| "ship-order".into()).child(
                            styles::button(Button::new(), true)
                                .child("Mark as Shipped")
                                .w_full()
                                .disabled(self.status(index) != "Paid")
                                .on_click(move |_, _, cx| {
                                    let _ = ship.update(cx, |this, cx| {
                                        this.shipped[index] = true;
                                        cx.notify();
                                    });
                                }),
                        ),
                    ),
                options,
            )
        });
        styles::stack()
            .relative()
            .child("Orders")
            .child(format!("{} this week", ORDERS.len()))
            .children(ORDERS.iter().enumerate().map(|(index, order)| {
                let view = root.clone();
                let total: u32 = order.items.iter().map(|(_, price)| price).sum();
                div()
                    .id(order.id)
                    .debug_selector(move || format!("order-{}", order.id))
                    .track_focus(&self.focus[index])
                    .tab_stop(true)
                    .aria_label(format!("Order #{}", order.id))
                    .role(gpui::Role::Button)
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .px_1()
                    .child(format!(
                        "#{} · {} · ${total} · {}",
                        order.id,
                        order.customer,
                        self.status(index)
                    ))
                    .on_click(move |_, window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.open = Some(index);
                            this.close.focus(window, cx);
                            cx.notify();
                        });
                    })
            }))
            .children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| OrderList {
        open: None,
        shipped: [false; ORDERS.len()],
        focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        close: cx.focus_handle().tab_stop(true),
    })
}
