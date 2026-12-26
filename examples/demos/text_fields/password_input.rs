use super::*;
use gpui_ui_sdk::password_input::{
    PasswordInput, PasswordInputControl, PasswordInputToggle, create_password_input_controller,
};

const SHOW: &str = "Show password";

example_list!(
    ("basic", |_, _| field(
        "Password",
        base(PasswordInput::new(), SHOW, false, false)
    )
    .into_any_element()),
    ("caps-lock", |_, _| field(
        "Password",
        base(PasswordInput::new(), SHOW, true, false)
    )
    .into_any_element()),
    ("controlled", controlled),
    ("controller", commands),
    ("default-visible", |_, _| field(
        "Wi-Fi password",
        base(
            PasswordInput::new()
                .default_value("maple-orbit-42")
                .default_visible(true),
            SHOW,
            false,
            false,
        )
    )
    .into_any_element()),
    ("disabled", |_, _| field(
        "Password",
        base(
            PasswordInput::new().default_value("hunter22"),
            SHOW,
            false,
            false
        )
    )
    .disabled(true)
    .into_any_element()),
    ("form", sign_in),
    ("new-password", |window, cx| new_password(false, window, cx)),
    ("read-only", |_, _| field(
        "Recovery key",
        base(
            PasswordInput::new()
                .read_only(true)
                .default_value("7Hq2-vX9p-Lm4c")
                .auto_complete("off"),
            "Show recovery key",
            false,
            false
        )
    )
    .into_any_element()),
    ("render", |_, _| field(
        "Password",
        base(PasswordInput::new(), SHOW, false, true)
    )
    .into_any_element()),
    ("rtl", |_, _| field(
        "كلمة المرور",
        base(PasswordInput::new(), "إظهار كلمة المرور", false, false).flex_row_reverse()
    )
    .into_any_element()),
    ("value", |window, cx| new_password(true, window, cx)),
);

fn base(root: PasswordInput, label: &'static str, warning: bool, custom: bool) -> PasswordInput {
    root.flex()
        .items_center()
        .gap(px(4.))
        .px(px(5.))
        .border_1()
        .rounded_md()
        .border_color(styles::colors().line)
        .child(PasswordInputControl::new().flex_1().min_w_0())
        .child(
            PasswordInputToggle::new()
                .px(px(6.))
                .py(px(4.))
                .aria_label(label)
                .with_state(move |part, state| {
                    part.child(if custom {
                        if state.visible { "Hide" } else { "Show" }
                    } else if state.visible {
                        "◉"
                    } else {
                        "◎"
                    })
                }),
        )
        .when(warning, |root| {
            root.with_state(|root, state| {
                root.children(
                    state
                        .caps_lock
                        .then(|| styles::hint().child("Caps Lock is on")),
                )
            })
        })
}

fn controlled(window: &mut Window, cx: &mut App) -> AnyElement {
    let visible = window.use_keyed_state("password-visibility", cx, |_, _| false);
    let current = *visible.read(cx);
    field(
        "Password",
        base(
            PasswordInput::new()
                .visible(current)
                .on_visible_change(move |next, details, _, cx| {
                    visible.update(cx, |visible, cx| {
                        *visible = *next;
                        cx.notify();
                    });
                    log(format!("Visible: {next} ({:?})", details.reason));
                }),
            SHOW,
            false,
            false,
        ),
    )
    .into_any_element()
}

fn commands(window: &mut Window, cx: &mut App) -> AnyElement {
    let controller = window
        .use_keyed_state("password-commands", cx, |_, _| {
            create_password_input_controller()
        })
        .read(cx)
        .clone();
    let suggest = controller.clone();
    let read = controller.clone();
    let clear = controller.clone();
    let toggle = controller.clone();
    let focus = controller.clone();
    let button = |text: &'static str| styles::button(Button::new().id(text), false).child(text);
    styles::stack()
        .child(
            styles::row()
                .child(button("Suggest").on_click(move |_, window, cx| {
                    suggest.set_value("plum-kettle-orbit-42", Default::default(), window, cx);
                    suggest.set_visible(true, Default::default(), window, cx);
                }))
                .child(button("Toggle").on_click(move |_, window, cx| {
                    toggle.toggle_visible(Default::default(), window, cx);
                }))
                .child(button("Clear").on_click(move |_, window, cx| {
                    clear.clear(Default::default(), window, cx);
                }))
                .child(button("Read").on_click(move |_, _, _| {
                    let status = if read.is_visible() { "shown" } else { "hidden" };
                    log(format!(
                        "{} characters, {status}",
                        read.get_value().encode_utf16().count()
                    ));
                }))
                .child(button("Focus").on_click(move |_, window, cx| focus.focus(window, cx))),
        )
        .child(
            field(
                "New password",
                base(
                    PasswordInput::new()
                        .controller(&controller)
                        .auto_complete("new-password"),
                    SHOW,
                    false,
                    false,
                ),
            )
            .name("new-password"),
        )
        .into_any_element()
}

fn new_password(strength: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let password = window.use_keyed_state("new-password-draft", cx, |_, _| SharedString::default());
    let current = password.read(cx).clone();
    let length = current.encode_utf16().count();
    let number = current.chars().any(|ch| ch.is_ascii_digit());
    let mixed_case = current.chars().any(|ch| ch.is_ascii_lowercase())
        && current.chars().any(|ch| ch.is_ascii_uppercase());
    let symbol = current.chars().any(|ch| !ch.is_ascii_alphanumeric());
    let name = if strength {
        "New password"
    } else {
        "Create a password"
    };
    let view = field(
        name,
        base(
            PasswordInput::new()
                .value(current)
                .auto_complete("new-password")
                .on_value_change(move |next, _, _, cx| {
                    password.update(cx, |password, cx| {
                        *password = next.clone();
                        cx.notify();
                    });
                }),
            SHOW,
            false,
            false,
        ),
    )
    .name("new-password");
    if strength {
        let score = [length >= 8, length >= 12, mixed_case, number && symbol]
            .into_iter()
            .filter(|met| *met)
            .count();
        let colors = styles::colors();
        view.child(styles::row().children((1..=4).map(|step| {
            div().flex_1().h(px(4.)).rounded_sm().bg(if step <= score {
                colors.ink
            } else {
                colors.surface_2
            })
        })))
        .into_any_element()
    } else {
        view.child(
            div()
                .id("password-requirements")
                .role(gpui::Role::List)
                .aria_label("Password requirements")
                .flex()
                .flex_col()
                .children(
                    [
                        ("At least 8 characters", length >= 8),
                        ("A number", number),
                        ("An uppercase and a lowercase letter", mixed_case),
                    ]
                    .map(|(label, met)| {
                        let prefix = if met { "Done" } else { "To do" };
                        div()
                            .id(label)
                            .role(gpui::Role::ListItem)
                            .child(format!("{prefix}: {label}"))
                    }),
                ),
        )
        .into_any_element()
    }
}

fn sign_in(_: &mut Window, _: &mut App) -> AnyElement {
    styles::stack()
        .child(
            Form::new()
                .id("sign-in")
                .on_submit(|data, _, _| {
                    let value = |name| {
                        data.get(name)
                            .and_then(gpui_ui_sdk::forms::FormValue::as_text)
                            .map_or("", |value| value.as_str())
                    };
                    log(format!(
                        "Signed in as {}, with a password of {} characters",
                        value("email"),
                        value("password").encode_utf16().count()
                    ));
                })
                .child(field(
                    "Email",
                    input_style(
                        Input::new()
                            .r#type(InputType::Email)
                            .name("email")
                            .required(true)
                            .auto_complete("username"),
                    ),
                )),
        )
        .child(field(
            "Password",
            base(
                PasswordInput::new()
                    .name("password")
                    .required(true)
                    .form("sign-in"),
                SHOW,
                false,
                false,
            ),
        ))
        .child(
            styles::row()
                .child(
                    styles::button(
                        Button::new().r#type(ButtonType::Submit).form("sign-in"),
                        true,
                    )
                    .child("Sign In"),
                )
                .child(
                    styles::button(
                        Button::new().r#type(ButtonType::Reset).form("sign-in"),
                        false,
                    )
                    .child("Reset"),
                ),
        )
        .into_any_element()
}
