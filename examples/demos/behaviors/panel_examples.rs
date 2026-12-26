use crate::shared::{log, styles};
use gpui::{App, Context, Entity, FocusHandle, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    input::Input,
    label::Label,
    motion::{PanelBinding, PanelOpening, PanelOptions, PresencePhase, bind_panel},
};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Example {
    Basic,
    Faq,
    Findable,
    Recipe,
    Filters,
    Order,
}

const FAQ: [(&str, &str); 5] = [
    (
        "When will my order arrive?",
        "Most orders arrive in 3 to 5 working days. We email you a tracking link as soon as the parcel leaves us.",
    ),
    (
        "Can I change my delivery address?",
        "Yes, until the order ships. Open it from your account and choose a new address.",
    ),
    (
        "How do returns work?",
        "Send anything back within 30 days, unused and in its box. Print a free label from your account and drop the parcel at any post office.",
    ),
    (
        "Do you ship abroad?",
        "We deliver to 40 countries. Any customs fees show at checkout, so there's nothing to pay at the door.",
    ),
    (
        "Can I send an order as a gift?",
        "Tick Gift at checkout. We leave prices off the slip and add your note.",
    ),
];
const BASIC: [(&str, &str); 3] = [
    (
        "Can I get a refund?",
        "Yes, within 30 days of buying, no questions asked.",
    ),
    (
        "Can I add seats later?",
        "Any time. You pay for the rest of the month only.",
    ),
    (
        "Can I export my data?",
        "Everything exports to CSV or JSON from Settings.",
    ),
];
const RELEASES: [(&str, &str); 3] = [
    (
        "3.0",
        "Dark mode follows your system, and the sidebar remembers its width.",
    ),
    (
        "2.4",
        "Drafts save while you're offline and sync once you're back.",
    ),
    ("2.3", "Export a board as a PDF, with one page per column."),
];
const RECIPE: [(&str, &str); 1] = [(
    "Show method",
    "Soften the onion in butter, add the tomatoes and stock, and simmer for twenty minutes. Blend until smooth.",
)];
const FILTERS: [(&str, &str); 3] = [("Category", ""), ("Color", ""), ("Price", "")];
const ORDER: [(&str, &str); 2] = [("Items", ""), ("Discount code", "")];
const OPTIONS: [&[&str]; 3] = [
    &["Shirts", "Trousers", "Jackets"],
    &["Blue", "Green", "Sand", "Black"],
    &["Under $50", "$50 to $100", "Over $100"],
];
const PRODUCTS: [(&str, &str, &str, u32); 8] = [
    ("Linen Shirt", "Shirts", "Sand", 48),
    ("Oxford Shirt", "Shirts", "Blue", 56),
    ("Flannel Shirt", "Shirts", "Green", 62),
    ("Chino Trousers", "Trousers", "Sand", 68),
    ("Wool Trousers", "Trousers", "Black", 120),
    ("Denim Jacket", "Jackets", "Blue", 95),
    ("Rain Jacket", "Jackets", "Green", 140),
    ("Field Jacket", "Jackets", "Black", 160),
];

fn rows(example: Example) -> &'static [(&'static str, &'static str)] {
    match example {
        Example::Basic => &BASIC,
        Example::Faq => &FAQ,
        Example::Findable => &RELEASES,
        Example::Recipe => &RECIPE,
        Example::Filters => &FILTERS,
        Example::Order => &ORDER,
    }
}

struct Entry {
    trigger: FocusHandle,
    panel: Entity<PanelBinding>,
}

struct Panels {
    example: Example,
    entries: Vec<Entry>,
    query: SharedString,
    code_applied: bool,
    invalid_code: bool,
    filters: [Vec<&'static str>; 3],
}

impl Panels {
    fn open(
        &mut self,
        index: usize,
        open: bool,
        how: PanelOpening,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if open && self.example == Example::Faq {
            for (other, entry) in self.entries.iter().enumerate() {
                if other != index {
                    entry
                        .panel
                        .update(cx, |panel, cx| panel.set_open(false, how, window, cx));
                }
            }
        }
        self.entries[index]
            .panel
            .update(cx, |panel, cx| panel.set_open(open, how, window, cx));
        cx.notify();
    }
}

impl Render for Panels {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.example;
        let colors = styles::colors();
        let view = cx.weak_entity();
        let title = match kind {
            Example::Basic => "Frequently asked questions",
            Example::Faq => "Delivery and returns",
            Example::Findable => "Release notes",
            Example::Recipe => "Tomato soup",
            Example::Filters => "Filters",
            Example::Order => "Order summary",
        };
        let mut shell = styles::stack().child(title);
        if matches!(kind, Example::Findable | Example::Recipe | Example::Faq) {
            let search = view.clone();
            let edit = view.clone();
            shell = shell
                .child(
                    Input::new()
                        .aria_label("Find text")
                        .placeholder("Find text in panels")
                        .on_value_change(move |query, _, _, cx| {
                            let _ = edit.update(cx, |this, _| this.query = query.clone());
                        }),
                )
                .child(styles::button(Button::new(), false).child("Find").on_click(
                    move |_, window, cx| {
                        let _ = search.update(cx, |this, cx| {
                            let query = this.query.trim().to_lowercase();
                            if !query.is_empty() {
                                for (i, (_, body)) in rows(kind).iter().enumerate() {
                                    if body.to_lowercase().contains(query.as_str()) {
                                        this.entries[i]
                                            .panel
                                            .update(cx, |panel, cx| panel.reveal(window, cx));
                                        if kind == Example::Faq {
                                            break;
                                        }
                                    }
                                }
                            }
                        });
                    },
                ));
        }
        for (index, (heading, details)) in rows(kind).iter().enumerate() {
            let entry = &self.entries[index];
            let open = matches!(
                entry.panel.read(cx).phase(cx),
                PresencePhase::Entering | PresencePhase::Shown
            );
            let toggle = view.clone();
            let close = view.clone();
            let trigger = div()
                .id(("panel-trigger", index))
                .debug_selector(move || format!("panel-trigger-{index}"))
                .track_focus(&entry.trigger)
                .tab_stop(true)
                .role(gpui::Role::Button)
                .aria_expanded(open)
                .aria_label(*heading)
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .p_1()
                .child(if kind == Example::Recipe && open {
                    "Hide method"
                } else {
                    heading
                })
                .on_click(move |_, window, cx| {
                    let _ = toggle.update(cx, |this, cx| {
                        this.open(index, !open, PanelOpening::Animate, window, cx)
                    });
                });
            let mut contents = styles::stack()
                .id(("panel-content", index))
                .debug_selector(move || format!("panel-content-{index}"))
                .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        let _ = close.update(cx, |this, cx| {
                            this.open(index, false, PanelOpening::Animate, window, cx)
                        });
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
            if kind == Example::Filters {
                contents = contents.children(OPTIONS[index].iter().copied().map(|value| {
                    let filter = view.clone();
                    Label::new()
                        .map(styles::check_label)
                        .child(
                            Checkbox::new()
                                .checked(self.filters[index].contains(&value))
                                .map(styles::checkbox)
                                .on_checked_change(move |checked, _, _, cx| {
                                    let _ = filter.update(cx, |this, cx| {
                                        if *checked == true.into() {
                                            this.filters[index].push(value);
                                        } else {
                                            this.filters[index].retain(|key| *key != value);
                                        }
                                        cx.notify();
                                    });
                                })
                                .child(
                                    CheckboxIndicator::new()
                                        .map(styles::checkbox_indicator)
                                        .child(styles::check_icon()),
                                ),
                        )
                        .child(value)
                }));
            } else if kind == Example::Order && index == 0 {
                contents = contents.children([
                    "Canvas Tote · 1 × $38.00",
                    "Ceramic Mug · 2 × $18.00",
                    "Wool Blanket · 1 × $90.00",
                ]);
            } else if kind == Example::Order {
                let entry = view.clone();
                let apply = view.clone();
                contents = contents
                    .child(
                        Input::new()
                            .aria_label("Discount code")
                            .placeholder("WELCOME10")
                            .border_1()
                            .border_color(colors.line)
                            .p_1()
                            .on_value_change(move |value, _, _, cx| {
                                let _ = entry.update(cx, |this, _| this.query = value.clone());
                            }),
                    )
                    .child(
                        styles::button(Button::new(), false)
                            .child("Apply")
                            .on_click(move |_, _, cx| {
                                let _ = apply.update(cx, |this, cx| {
                                    this.code_applied =
                                        this.query.trim().eq_ignore_ascii_case("WELCOME10");
                                    this.invalid_code = !this.code_applied;
                                    cx.notify();
                                });
                            }),
                    )
                    .children(self.invalid_code.then_some("That code isn't available."));
            } else {
                contents = contents.child(*details);
            }
            shell = shell.child(trigger).children(entry.panel.read(cx).element(
                ("details", index),
                contents,
                cx,
            ));
        }
        if kind == Example::Filters {
            shell = shell.children(
                PRODUCTS
                    .iter()
                    .filter(|(_, category, color, price)| {
                        let range = if *price < 50 {
                            "Under $50"
                        } else if *price <= 100 {
                            "$50 to $100"
                        } else {
                            "Over $100"
                        };
                        [*category, *color, range]
                            .into_iter()
                            .enumerate()
                            .all(|(i, value)| {
                                self.filters[i].is_empty() || self.filters[i].contains(&value)
                            })
                    })
                    .map(|(name, _, color, price)| {
                        div()
                            .text_sm()
                            .child(format!("{name} · {color} · ${price}"))
                    }),
            );
        } else if kind == Example::Order {
            shell = shell
                .child("Subtotal · $164.00")
                .child("Shipping · Free")
                .children(self.code_applied.then_some("WELCOME10 · −$16.40"))
                .child(if self.code_applied {
                    "Total · $147.60"
                } else {
                    "Total · $164.00"
                });
        }
        shell
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx: &mut Context<Panels>| {
        let view = cx.weak_entity();
        let entries = rows(example)
            .iter()
            .enumerate()
            .map(|(index, (heading, _))| {
                let reveal = view.clone();
                let trigger = cx.focus_handle().tab_stop(true);
                let findable =
                    matches!(example, Example::Findable | Example::Recipe | Example::Faq);
                let initially_open = (example == Example::Faq && index == 0)
                    || (example == Example::Filters && index != 1);
                let panel = bind_panel(
                    initially_open,
                    PanelOptions {
                        trigger: Some(trigger.clone()),
                        on_settled: Some(Rc::new(move |open, _, _| {
                            log(format!(
                                "{heading}: {}",
                                if open { "open" } else { "closed" }
                            ))
                        })),
                        on_reveal: findable.then(|| {
                            Rc::new(move |window: &mut Window, cx: &mut App| {
                                let reveal = reveal.clone();
                                window.defer(cx, move |window, cx| {
                                    let _ = reveal.update(cx, |this, cx| {
                                        this.open(index, true, PanelOpening::Instant, window, cx)
                                    });
                                });
                            }) as Rc<dyn Fn(&mut Window, &mut App)>
                        }),
                        ..Default::default()
                    },
                    cx,
                );
                Entry { trigger, panel }
            })
            .collect();
        Panels {
            example,
            entries,
            query: SharedString::default(),
            code_applied: false,
            invalid_code: false,
            filters: std::array::from_fn(|_| Vec::new()),
        }
    })
}
