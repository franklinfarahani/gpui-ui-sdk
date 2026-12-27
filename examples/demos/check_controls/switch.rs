use super::*;
use gpui_ui_sdk::switch::{
    Switch, SwitchCheckedChangeReason, SwitchThumb, create_switch_controller,
};
use std::time::Duration;

example_list!(
    ("async", saving),
    ("basic", |_, _| row(
        "Airplane mode",
        Switch::new(),
        None,
        false
    )
    .into_any_element()),
    ("choice-card", |_, _| styles::stack()
        .child(
            row(
                "Public profile",
                Switch::new().default_checked(true),
                Some("Anyone can see your name and photo."),
                false
            )
            .border_1()
            .rounded_md()
            .p(px(8.))
        )
        .child(
            row(
                "Show activity status",
                Switch::new(),
                Some("Teammates can see when you're online."),
                false
            )
            .border_1()
            .rounded_md()
            .p(px(8.))
        )
        .into_any_element()),
    ("controlled", controlled),
    ("description", |_, _| row(
        "Weekly digest",
        Switch::new(),
        Some("A summary of your week, every Monday."),
        false
    )
    .into_any_element()),
    ("disabled", |_, _| styles::stack()
        .child(row("Product updates", Switch::new(), None, false))
        .child(row(
            "Security alerts",
            Switch::new().default_checked(true).disabled(true),
            None,
            false
        ))
        .into_any_element()),
    ("form", preferences),
    ("invalid", invalid),
    ("read-only", |_, _| row(
        "Encrypt backups",
        Switch::new()
            .name("encrypt")
            .default_checked(true)
            .read_only(true),
        Some("This setting is managed by your organization."),
        false
    )
    .into_any_element()),
    ("render", |_, _| row_with(
        "Theme",
        track(Switch::new(), 34., false, Some("☼")),
        None,
        false
    )
    .into_any_element()),
    ("rtl", |_, _| row("وضع الطيران", Switch::new(), None, true)
        .into_any_element()),
    ("size", |_, _| styles::stack()
        .child(row_with(
            "Compact",
            track(Switch::new(), 25., false, None),
            None,
            false
        ))
        .child(row_with(
            "Default",
            track(Switch::new().default_checked(true), 34., false, None),
            None,
            false
        ))
        .into_any_element()),
);

pub(crate) fn track(root: Switch, width: f32, rtl: bool, glyph: Option<&'static str>) -> Switch {
    let colors = styles::colors();
    let thumb = width * 0.42;
    root.w(px(width))
        .h(px(thumb + 6.))
        .px(px(3.))
        .rounded_md()
        .flex()
        .items_center()
        .with_state(move |part, state| {
            part.bg(if state.checked {
                colors.ink
            } else {
                colors.line
            })
            .when(state.checked != rtl, |part| part.justify_end())
            .when(state.disabled, |part| part.opacity(0.55))
        })
        .child(
            SwitchThumb::new()
                .flex()
                .items_center()
                .justify_center()
                .size(px(thumb))
                .rounded_md()
                .bg(colors.paper)
                .children(glyph),
        )
}

fn row(label: &'static str, root: Switch, help: Option<&'static str>, rtl: bool) -> Field {
    row_with(label, track(root, 34., rtl, None), help, rtl)
}

fn row_with(label: &'static str, root: Switch, help: Option<&'static str>, rtl: bool) -> Field {
    Field::new()
        .flex()
        .items_center()
        .gap(px(10.))
        .when(rtl, |row| row.flex_row_reverse())
        .child(
            div()
                .flex()
                .flex_col()
                .child(FieldLabel::new().map(styles::field_label).child(label))
                .children(help.map(|help| FieldDescription::new().child(help))),
        )
        .child(root)
}

fn controlled(window: &mut Window, cx: &mut App) -> AnyElement {
    let handle = window
        .use_keyed_state("switch-wifi", cx, |_, _| create_switch_controller())
        .read(cx)
        .clone();
    let checked = window.use_keyed_state("switch-wifi-checked", cx, |_, _| true);
    let value = *checked.read(cx);
    let toggle = handle.clone();
    styles::stack()
        .child(button("Toggle").on_click(move |_, window, cx| {
            toggle.toggle(Default::default(), window, cx);
        }))
        .child(row(
            "Wi-Fi",
            Switch::new()
                .controller(&handle)
                .checked(value)
                .on_checked_change(move |value, details, _, cx| {
                    checked.update(cx, |checked, cx| {
                        *checked = *value;
                        cx.notify();
                    });
                    let status = if *value { "On" } else { "Off" };
                    log(format!("{status} ({:?})", details.reason));
                }),
            None,
            false,
        ))
        .into_any_element()
}

fn saving(window: &mut Window, cx: &mut App) -> AnyElement {
    let handle = window
        .use_keyed_state("switch-backups", cx, |_, _| create_switch_controller())
        .read(cx)
        .clone();
    let saving = window.use_keyed_state("switch-backups-saving", cx, |_, _| false);
    let busy = *saving.read(cx);
    let write = handle.clone();
    let input =
        Switch::new()
            .controller(&handle)
            .on_checked_change(move |value, details, window, cx| {
                if details.reason == SwitchCheckedChangeReason::Imperative
                    && details.source != gpui_ui_sdk::kernel::ChangeSource::Agent
                {
                    return;
                }
                details.cancel();
                if *saving.read(cx) {
                    return;
                }
                saving.update(cx, |saving, cx| {
                    *saving = true;
                    cx.notify();
                });
                log("Saving…");
                let delay = cx.background_executor().timer(Duration::from_millis(800));
                let saving = saving.clone();
                let write = write.clone();
                let value = *value;
                window
                    .spawn(cx, async move |cx| {
                        delay.await;
                        _ = cx.update(|window, cx| {
                            write.set_checked(value, Default::default(), window, cx);
                            saving.update(cx, |saving, cx| {
                                *saving = false;
                                cx.notify();
                            });
                            log(if value { "Saved: on" } else { "Saved: off" });
                        });
                    })
                    .detach();
            });
    row_with(
        "Automatic backups",
        track(input, 34., false, busy.then_some("◌")),
        None,
        false,
    )
    .into_any_element()
}

fn preferences(_: &mut Window, _: &mut App) -> AnyElement {
    Form::new()
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_submit(|data, _, _| submission(data))
        .child(
            FieldSet::new()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(FieldSetLegend::new().child("Email notifications"))
                .child(row(
                    "Product updates",
                    Switch::new().name("updates"),
                    None,
                    false,
                ))
                .child(row(
                    "Security alerts",
                    Switch::new().name("security").default_checked(true),
                    None,
                    false,
                ))
                .child(row(
                    "Weekly digest",
                    Switch::new()
                        .name("digest")
                        .value("weekly")
                        .default_checked(true),
                    None,
                    false,
                )),
        )
        .child(form_buttons("Save", true))
        .into_any_element()
}

fn invalid(_: &mut Window, _: &mut App) -> AnyElement {
    Form::new()
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_submit(|data, _, _| submission(data))
        .child(
            row(
                "Two-factor authentication",
                Switch::new().name("two-factor").required(true),
                Some("Required for admins of this workspace."),
                false,
            )
            .child(styles::field_error(
                FieldError::new()
                    .r#match(ValidityKey::ValueMissing)
                    .child("Turn this on to continue."),
            )),
        )
        .child(form_buttons("Continue", false))
        .into_any_element()
}
