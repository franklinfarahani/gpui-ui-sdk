use super::*;
use gpui_ui_sdk::checkbox::{
    Checkbox, CheckboxGroup, CheckboxIndicator, create_checkbox_controller,
    create_checkbox_group_controller,
};
use gpui_ui_sdk::forms::CheckedState;

const TERMS: &str = "Accept terms and conditions";
const TOPPINGS: [(&str, &str); 4] = [
    ("cheese", "Cheese"),
    ("mushrooms", "Mushrooms"),
    ("olives", "Olives"),
    ("peppers", "Peppers"),
];
const DAYS: [(&str, &str); 7] = [
    ("mon", "Monday"),
    ("tue", "Tuesday"),
    ("wed", "Wednesday"),
    ("thu", "Thursday"),
    ("fri", "Friday"),
    ("sat", "Saturday"),
    ("sun", "Sunday"),
];

example_list!(
    ("basic", |_, _| choice(Checkbox::new(), TERMS, None, false)
        .into_any_element()),
    ("controlled", controlled),
    ("description", |_, _| choice(
        Checkbox::new(),
        TERMS,
        Some("By clicking this checkbox, you agree to the terms and conditions."),
        false
    )
    .into_any_element()),
    ("disabled", |_, _| styles::stack()
        .child(choice(
            Checkbox::new().default_checked(true),
            "Product updates",
            None,
            false
        ))
        .child(choice(
            Checkbox::new().default_checked(true).disabled(true),
            "Security alerts",
            None,
            false
        ))
        .into_any_element()),
    ("form", terms),
    ("group-controlled", schedule),
    ("group-disabled", groups_disabled),
    ("group-field", group_form),
    ("group-parent", |_, _| styles::stack()
        .child("Toppings")
        .child(group(
            CheckboxGroup::new()
                .aria_label("Toppings")
                .default_value(["cheese", "olives"])
                .all_values(TOPPINGS.map(|(key, _)| key)),
            &TOPPINGS,
            true,
            false
        ))
        .into_any_element()),
    ("group-rtl", |_, _| styles::stack()
        .items_end()
        .child("الإضافات")
        .child(group(
            CheckboxGroup::new()
                .aria_label("الإضافات")
                .default_value(["cheese"]),
            &[
                ("cheese", "جبن"),
                ("mushrooms", "فطر"),
                ("olives", "زيتون"),
                ("peppers", "فلفل")
            ],
            false,
            true
        ))
        .into_any_element()),
    ("group", |_, _| styles::stack()
        .child("Toppings")
        .child(group(
            CheckboxGroup::new()
                .aria_label("Toppings")
                .default_value(["cheese"]),
            &TOPPINGS,
            false,
            false
        ))
        .into_any_element()),
    ("indicator", |_, _| styles::stack()
        .children(
            [
                ("Write the release notes", false),
                ("Update the changelog", true),
                ("Tag the release", false)
            ]
            .map(|(label, done)| choice(
                Checkbox::new().default_checked(done),
                label,
                None,
                false
            ))
        )
        .into_any_element()),
    ("read-only", |_, _| choice(
        Checkbox::new()
            .name("two-factor")
            .read_only(true)
            .default_checked(true),
        "Require two-factor authentication",
        Some("Your organization requires this setting."),
        false
    )
    .into_any_element()),
    ("render", |_, _| styles::stack()
        .children(
            [
                ("design", "Design", true),
                ("engineering", "Engineering", false),
                ("marketing", "Marketing", false),
                ("sales", "Sales", false)
            ]
            .map(|(value, label, checked)| choice(
                Checkbox::new()
                    .name("topics")
                    .value(value)
                    .default_checked(checked),
                label,
                None,
                false
            ))
        )
        .into_any_element()),
    ("rtl", |_, _| styles::stack()
        .child(choice(Checkbox::new(), "قبول الشروط والأحكام", None, true))
        .child(choice(
            Checkbox::new().default_checked(true),
            "تفعيل الإشعارات",
            None,
            true
        ))
        .into_any_element()),
    ("table", team_table),
);

fn mark(check: Checkbox) -> Checkbox {
    let colors = styles::colors();
    check
        .flex()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded_sm()
        .border_1()
        .border_color(colors.line)
        .child(
            CheckboxIndicator::new().with_state(|part, state| {
                part.child(if state.indeterminate { "−" } else { "✓" })
            }),
        )
}

fn choice(check: Checkbox, label: &'static str, help: Option<&'static str>, rtl: bool) -> Field {
    Field::new()
        .flex()
        .items_center()
        .gap(px(8.))
        .when(rtl, |row| row.flex_row_reverse())
        .child(mark(check))
        .child(
            div()
                .flex()
                .flex_col()
                .child(FieldLabel::new().map(styles::field_label).child(label))
                .children(help.map(|help| FieldDescription::new().child(help))),
        )
}

fn group(
    root: CheckboxGroup,
    choices: &[(&'static str, &'static str)],
    parent: bool,
    rtl: bool,
) -> CheckboxGroup {
    root.flex()
        .flex_col()
        .gap(px(6.))
        .children(parent.then(|| choice(Checkbox::new().parent(true), "Select all", None, rtl)))
        .children(
            choices
                .iter()
                .map(|&(value, label)| choice(Checkbox::new().value(value), label, None, rtl)),
        )
}

fn controlled(window: &mut Window, cx: &mut App) -> AnyElement {
    let controller = window
        .use_keyed_state("check-updates", cx, |_, _| create_checkbox_controller())
        .read(cx)
        .clone();
    let state = window.use_keyed_state("check-checked", cx, |_, _| CheckedState::Unchecked);
    let checked = *state.read(cx);
    let toggle = controller.clone();
    styles::stack()
        .child(button("Toggle").on_click(move |_, window, cx| {
            toggle.toggle(Default::default(), window, cx);
        }))
        .child(choice(
            Checkbox::new()
                .controller(&controller)
                .checked(checked)
                .on_checked_change(move |value, details, _, cx| {
                    state.update(cx, |state, cx| {
                        *state = *value;
                        cx.notify();
                    });
                    log(format!(
                        "{value:?} ({})",
                        gpui_ui_sdk::kernel::ChangeReason::from(details.reason).as_str()
                    ));
                }),
            "Email me about product updates",
            None,
            false,
        ))
        .into_any_element()
}

fn terms(_: &mut Window, _: &mut App) -> AnyElement {
    Form::new()
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_submit(|data, _, _| submission(data))
        .child(choice(
            Checkbox::new().name("terms").value("yes").required(true),
            TERMS,
            Some("You agree to our Terms of Service and Privacy Policy."),
            false,
        ))
        .child(choice(
            Checkbox::new()
                .name("newsletter")
                .value("weekly")
                .default_checked(true),
            "Send me the weekly newsletter",
            Some("Product news and tips, once a week. Unsubscribe anytime."),
            false,
        ))
        .child(form_buttons("Create Account", true))
        .into_any_element()
}

fn schedule(window: &mut Window, cx: &mut App) -> AnyElement {
    let controller = window
        .use_keyed_state("check-schedule", cx, |_, _| {
            create_checkbox_group_controller()
        })
        .read(cx)
        .clone();
    let values = window.use_keyed_state("check-days", cx, |_, _| {
        vec![SharedString::from("mon"), "tue".into()]
    });
    let held = values.read(cx).clone();
    let select = controller.clone();
    let clear = controller.clone();
    let root = CheckboxGroup::new()
        .aria_label("Working days")
        .controller(&controller)
        .value(held)
        .on_value_change(move |next, details, _, cx| {
            let names = DAYS
                .iter()
                .filter_map(|(key, name)| {
                    next.iter()
                        .any(|value| value.as_ref() == *key)
                        .then_some(*name)
                })
                .collect::<Vec<_>>();
            let names = if names.is_empty() {
                "No days".into()
            } else {
                names.join(", ")
            };
            log(format!(
                "{names} ({})",
                gpui_ui_sdk::kernel::ChangeReason::from(details.reason).as_str()
            ));
            values.update(cx, |values, cx| {
                values.clone_from(next);
                cx.notify();
            });
        });
    styles::stack()
        .child(
            styles::row()
                .child(button("Select Weekdays").on_click(move |_, window, cx| {
                    select.set_value(
                        ["mon", "tue", "wed", "thu", "fri"],
                        Default::default(),
                        window,
                        cx,
                    );
                }))
                .child(button("Clear").on_click(move |_, window, cx| {
                    clear.set_value(Vec::<SharedString>::new(), Default::default(), window, cx);
                })),
        )
        .child("Working days")
        .child(group(root, &DAYS, false, false))
        .into_any_element()
}

fn groups_disabled(_: &mut Window, _: &mut App) -> AnyElement {
    let folders = [
        ("desktop", "Desktop", true),
        ("projects", "Projects", false),
        ("downloads", "Downloads", false),
    ];
    styles::stack()
        .child(
            styles::stack()
                .child("Backups")
                .child("Managed by your organization.")
                .child(group(
                    CheckboxGroup::new()
                        .aria_label("Backups")
                        .disabled(true)
                        .default_value(["photos", "documents"]),
                    &[
                        ("photos", "Photos"),
                        ("documents", "Documents"),
                        ("messages", "Messages"),
                    ],
                    false,
                    false,
                )),
        )
        .child(
            styles::stack().child("Sync folders").child(
                CheckboxGroup::new()
                    .aria_label("Sync folders")
                    .default_value(["desktop"])
                    .all_values(folders.map(|(value, _, _)| value))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(choice(
                        Checkbox::new().parent(true),
                        "Select all",
                        None,
                        false,
                    ))
                    .children(folders.map(|(value, label, disabled)| {
                        choice(
                            Checkbox::new().value(value).disabled(disabled),
                            label,
                            None,
                            false,
                        )
                    })),
            ),
        )
        .into_any_element()
}

fn group_form(_: &mut Window, _: &mut App) -> AnyElement {
    Form::new()
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_submit(|data, _, _| {
            let entries = data
                .iter()
                .filter_map(|(name, value)| {
                    crate::shared::form_text(value).map(|value| format!("{name}={value}"))
                })
                .collect::<Vec<_>>();
            log(format!("Saved {}", entries.join("&")));
        })
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().child("Notifications"))
                .child(FieldDescription::new().child("Choose how we tell you about your orders."))
                .child(group(
                    CheckboxGroup::new()
                        .aria_label("Notifications")
                        .name("notifications")
                        .required(true),
                    &[
                        ("email", "Email"),
                        ("sms", "SMS"),
                        ("push", "Push notifications"),
                    ],
                    false,
                    false,
                ))
                .child(styles::field_error(
                    FieldError::new()
                        .r#match(ValidityKey::ValueMissing)
                        .child("Choose at least one way to be notified."),
                )),
        )
        .child(form_buttons("Save", false))
        .into_any_element()
}

fn team_table(window: &mut Window, cx: &mut App) -> AnyElement {
    let held = window.use_keyed_state("check-team", cx, |_, _| vec![SharedString::from("hollis")]);
    let value = held.read(cx).clone();
    CheckboxGroup::new()
        .aria_label("Team members")
        .all_values(["hollis", "ines", "kofi", "wren"])
        .value(value)
        .on_value_change(move |next, _, _, cx| {
            log(format!("{} of 4 selected", next.len()));
            held.update(cx, |held, cx| {
                held.clone_from(next);
                cx.notify();
            });
        })
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            styles::row()
                .child(mark(Checkbox::new().parent(true).aria_label("Select all")))
                .child("Name")
                .child("Email")
                .child("Role"),
        )
        .children(
            [
                ("hollis", "Hollis Grant", "hollis@example.com", "Owner"),
                ("ines", "Inès Moreau", "ines@example.com", "Editor"),
                ("kofi", "Kofi Mensah", "kofi@example.com", "Viewer"),
                ("wren", "Wren Takahashi", "wren@example.com", "Editor"),
            ]
            .map(|(id, name, email, role)| {
                styles::row()
                    .child(mark(
                        Checkbox::new()
                            .value(id)
                            .aria_label(format!("Select {name}")),
                    ))
                    .child(name)
                    .child(email)
                    .child(role)
            }),
        )
        .into_any_element()
}
