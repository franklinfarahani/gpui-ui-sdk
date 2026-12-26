use super::*;
use gpui_ui_sdk::radio::{Radio, RadioGroup, RadioIndicator, create_radio_group_controller};
use std::{cell::RefCell, rc::Rc};

const SPEEDS: &[(&str, &str)] = &[
    ("standard", "Standard"),
    ("express", "Express"),
    ("overnight", "Overnight"),
];
const THEMES: &[(&str, &str)] = &[("light", "Light"), ("dark", "Dark"), ("system", "System")];

example_list!(
    ("basic", |_, _| choices(
        "Shipping speed",
        RadioGroup::new().default_value("standard"),
        SPEEDS,
        false
    )
    .into_any_element()),
    ("choice-card", |_, _| described(
        "Plan",
        RadioGroup::new().default_value("hobby"),
        &[
            ("hobby", "Hobby", "Free for personal projects."),
            ("pro", "Pro", "$20 per month for growing teams."),
            ("enterprise", "Enterprise", "Custom pricing and support."),
        ],
        true
    )
    .into_any_element()),
    ("controlled", controlled),
    ("description", |_, _| described(
        "Email notifications",
        RadioGroup::new().default_value("daily"),
        &[
            ("instant", "Instantly", "An email right away."),
            ("daily", "Daily digest", "One email each morning."),
            ("weekly", "Weekly digest", "A summary every Monday."),
        ],
        false
    )
    .into_any_element()),
    ("disabled", disabled),
    ("form", shipping),
    ("indicator", |_, _| choices(
        "Theme",
        RadioGroup::new().default_value("system"),
        THEMES,
        false
    )
    .into_any_element()),
    ("invalid", invalid),
    ("legend", |_, _| FieldSet::new()
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(FieldSetLegend::new().child("Billing period"))
        .child(described(
            "Billing period",
            RadioGroup::new().default_value("monthly"),
            &[
                ("monthly", "Monthly", "$12 per month"),
                ("yearly", "Yearly", "$120 per year"),
            ],
            false
        ))
        .into_any_element()),
    ("read-only", |_, _| choices(
        "Your plan",
        RadioGroup::new().default_value("pro").read_only(true),
        &[("free", "Free"), ("pro", "Pro"), ("team", "Team")],
        false
    )
    .child(FieldDescription::new().child("Ask an admin to change plans."))
    .into_any_element()),
    ("render", |_, _| described(
        "Notify me about",
        RadioGroup::new().default_value("mentions"),
        &[
            ("all", "Everything", "Every message and update."),
            ("mentions", "Mentions", "Only when someone mentions you."),
            ("none", "Nothing", "Turn notifications off."),
        ],
        true
    )
    .into_any_element()),
    ("rtl", |_, _| choices(
        "سرعة الشحن",
        RadioGroup::new().default_value("express").rtl(true),
        &[
            ("standard", "عادي"),
            ("express", "سريع"),
            ("overnight", "خلال ليلة")
        ],
        true
    )
    .into_any_element()),
);

fn row(
    root: Radio,
    label: &'static str,
    detail: Option<&'static str>,
    rtl: bool,
    card: bool,
) -> Radio {
    let colors = styles::colors();
    root.aria_label(label)
        .flex()
        .items_center()
        .gap(px(8.))
        .when(rtl, |root| root.flex_row_reverse())
        .with_state(move |root, state| {
            root.when(card, |root| {
                root.p(px(6.))
                    .rounded_md()
                    .border_1()
                    .border_color(if state.checked {
                        colors.ink
                    } else {
                        colors.line
                    })
            })
            .when(state.disabled, |root| root.opacity(0.55))
        })
        .child(
            div()
                .rounded_md()
                .size(px(15.))
                .border_1()
                .border_color(colors.line)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    RadioIndicator::new()
                        .size(px(7.))
                        .rounded_md()
                        .bg(colors.ink),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(label)
                .children(detail.map(|detail| styles::hint().child(detail))),
        )
}

fn choices(
    label: &'static str,
    root: RadioGroup,
    options: &[(&'static str, &'static str)],
    rtl: bool,
) -> Field {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child(label))
        .child(
            root.flex().flex_col().gap(px(6.)).children(
                options
                    .iter()
                    .map(|&(value, label)| row(Radio::new(value), label, None, rtl, false)),
            ),
        )
}

fn described(
    label: &'static str,
    root: RadioGroup,
    options: &[(&'static str, &'static str, &'static str)],
    card: bool,
) -> Field {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child(label))
        .child(
            root.flex()
                .flex_col()
                .gap(px(6.))
                .children(options.iter().map(|&(value, label, detail)| {
                    row(Radio::new(value), label, Some(detail), false, card)
                })),
        )
}

fn controlled(window: &mut Window, cx: &mut App) -> AnyElement {
    let controller = window
        .use_keyed_state("radio-plans", cx, |_, _| create_radio_group_controller())
        .read(cx)
        .clone();
    let value = window
        .use_keyed_state("radio-held", cx, |_, _| {
            Rc::new(RefCell::new(Some(SharedString::from("pro"))))
        })
        .read(cx)
        .clone();
    let current = value.borrow().clone();
    let select = controller.clone();
    styles::stack()
        .child(button("Choose Team").on_click(move |_, _, cx| {
            select.set_value(Some("team".into()), Default::default(), cx);
        }))
        .child(choices(
            "Plan",
            RadioGroup::new()
                .controller(&controller)
                .value(current)
                .on_value_change(move |next, details| {
                    log(format!(
                        "{} ({:?})",
                        next.as_deref().unwrap_or("None"),
                        details.reason
                    ));
                    value.replace(next.clone());
                }),
            &[("starter", "Starter"), ("pro", "Pro"), ("team", "Team")],
            false,
        ))
        .into_any_element()
}

fn disabled(_: &mut Window, _: &mut App) -> AnyElement {
    styles::stack()
        .child(
            choices(
                "Theme",
                RadioGroup::new().default_value("light").disabled(true),
                THEMES,
                false,
            )
            .child(FieldDescription::new().child("Set by your organization.")),
        )
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().child("Backups"))
                .child(FieldDescription::new().child("Hourly backups need the Pro plan."))
                .child(
                    RadioGroup::new()
                        .default_value("daily")
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .children(
                            [
                                ("hourly", "Hourly", true),
                                ("daily", "Daily", false),
                                ("weekly", "Weekly", false),
                            ]
                            .map(|(value, label, disabled)| {
                                row(
                                    Radio::new(value).disabled(disabled),
                                    label,
                                    None,
                                    false,
                                    false,
                                )
                            }),
                        ),
                ),
        )
        .into_any_element()
}

fn shipping(_: &mut Window, _: &mut App) -> AnyElement {
    Form::new()
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_submit(|data, _, _| submission(data))
        .child(described(
            "Shipping speed",
            RadioGroup::new()
                .name("shipping")
                .required(true)
                .default_value("standard"),
            &[
                ("standard", "Standard", "Free, 5 to 7 days"),
                ("express", "Express", "$9, 2 days"),
                ("overnight", "Overnight", "$24, next day"),
            ],
            false,
        ))
        .child(form_buttons("Place Order", true))
        .into_any_element()
}

fn invalid(_: &mut Window, _: &mut App) -> AnyElement {
    Form::new()
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_submit(|data, _, _| submission(data))
        .child(
            choices(
                "Order updates",
                RadioGroup::new().name("updates").required(true),
                &[
                    ("email", "Email only"),
                    ("sms", "SMS only"),
                    ("both", "Email and SMS"),
                ],
                false,
            )
            .child(FieldDescription::new().child("Choose how we tell you about your orders."))
            .child(styles::field_error(
                FieldError::new().child("Choose how to get order updates."),
            )),
        )
        .child(form_buttons("Save", false))
        .into_any_element()
}
