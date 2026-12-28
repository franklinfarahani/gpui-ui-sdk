// Adapted from UI SDK's popup-share example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, Render, Role, SharedString, Window, div, hsla,
    prelude::*, px,
};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    form::Form,
    input::{Input, InputType},
    lists::ListItem,
    platform::{AnnounceOptions, announce},
    popups::{
        DIALOG_PRESET, PopupContentProps, PopupController, PopupOptions, PopupTriggerProps,
        create_popup, popup_backdrop, popup_close, popup_content, popup_description, popup_title,
        popup_trigger,
    },
    select::*,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const LINK: &str = "https://example.com/d/spring-launch";
const ACCESS: [(&str, &str); 3] = [
    ("edit", "Can edit"),
    ("comment", "Can comment"),
    ("view", "Can view"),
];
const TITLE: &str = "Share “Spring launch plan”";
const DESCRIPTION: &str = "People you invite can open this document.";

struct Person {
    name: SharedString,
    email: SharedString,
    access: Option<&'static str>,
}

struct Share {
    popup: PopupController,
    trigger: FocusHandle,
    content: FocusHandle,
    people: Rc<RefCell<Vec<Person>>>,
    form: Rc<RefCell<Invite>>,
}

#[derive(Default)]
struct Invite {
    draft: SharedString,
    hint: &'static str,
    copied: Rc<Cell<bool>>,
}

impl Invite {
    fn submit(&mut self, people: &mut Vec<Person>, window: &mut Window, cx: &mut App) {
        let email = self.draft.trim().to_lowercase();
        window.refresh();
        let Some((local, _)) = email.split_once('@').filter(|(local, host)| {
            !local.is_empty()
                && !host.contains('@')
                && !email.contains(char::is_whitespace)
                && host
                    .match_indices('.')
                    .any(|(i, _)| i > 0 && i + 1 < host.len())
        }) else {
            self.hint = "Enter an email address, like ana@example.com.";
            return;
        };
        let mut chars = local.chars();
        let name = format!("{}{}", chars.next().unwrap().to_uppercase(), chars.as_str());
        if !people.iter().any(|person| person.email.as_str() == email) {
            people.push(Person {
                name: name.clone().into(),
                email: email.into(),
                access: Some("view"),
            });
        }
        self.draft = SharedString::default();
        self.hint = "";
        announce(
            format!("{name} can view the document."),
            AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        );
    }
}

fn copy_link(copied: Rc<Cell<bool>>, window: &mut Window, cx: &mut App) {
    #[cfg(target_family = "wasm")]
    crate::preview_copy(LINK, window, cx, move |ok, window, _| {
        if ok {
            copied.set(true);
            window.refresh();
        } else {
            log("The browser blocked copying the link");
        }
    });
    #[cfg(not(target_family = "wasm"))]
    {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(LINK.to_owned()));
        copied.set(true);
        window.refresh();
    }
}

fn initial(name: &str) -> Div {
    div()
        .size(px(28.))
        .flex_none()
        .rounded_full()
        .bg(styles::colors().tint)
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .child(name.chars().take(1).collect::<String>())
}

fn person_row(person: &Person) -> impl IntoElement + use<> {
    let name = person.name.clone();
    let row = styles::row()
        .id(person.email.clone())
        .role(Role::ListItem)
        .aria_label(name.clone())
        .aria_description(person.email.clone())
        .gap_3()
        .child(initial(&name))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .flex_1()
                .child(div().truncate().child(name.clone()))
                .child(
                    styles::hint()
                        .truncate()
                        .text_xs()
                        .child(person.email.clone()),
                ),
        );
    let Some(access) = person.access else {
        return row.child(styles::hint().child("Owner"));
    };
    row.child(
        Select::new()
            .items(
                ACCESS.map(|(key, label)| {
                    gpui_ui_sdk::lists::ListEntry::from(ListItem::new(key, label))
                }),
            )
            .default_value(access)
            .child(
                SelectTrigger::new()
                    .aria_label(format!("Access for {name}"))
                    .map(styles::trigger)
                    .w(px(136.))
                    .min_w_0()
                    .h(px(28.))
                    .text_sm()
                    .child(SelectValue::new().map(styles::value))
                    .child(styles::trigger_icon()),
            )
            .child(
                SelectContent::new()
                    .map(styles::content)
                    .children(ACCESS.map(|(key, label)| {
                        SelectItem::new(key).map(styles::item).child(label).child(
                            SelectItemIndicator::new()
                                .map(styles::item_indicator)
                                .child(styles::check_icon()),
                        )
                    })),
            )
            .on_value_change(move |value, _, _, _| {
                log(format!("{name}: {}", value.as_deref().unwrap_or("null")))
            }),
    )
}

fn document(trigger: gpui::AnyElement, people: &[Person], wide: bool) -> Div {
    let c = styles::colors();
    let header = styles::row()
        .p_3()
        .pl_4()
        .border_b_1()
        .border_color(c.line_faint)
        .child(styles::Icon(
            "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8ZM14 2v6h6M8 13h8M8 17h6",
            18.,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Spring launch plan"),
                )
                .child(styles::hint().text_xs().child("Edited 2 hours ago")),
        )
        .when(wide, |row| {
            row.child(
                styles::row().gap_1().pr_1().children(
                    people
                        .iter()
                        .take(3)
                        .map(|person| initial(&person.name).size(px(26.))),
                ),
            )
        })
        .child(trigger);
    let page = styles::stack().p_4().pb_6().text_color(c.muted).text_sm()
            .child("We open the spring collection in three cities on the first of April. Each store runs a tasting evening that week.")
            .child("Sam owns the store calendar and Priya the menus. Add notes under each city as plans firm up.");
    div()
        .w_full()
        .overflow_hidden()
        .rounded_lg()
        .bg(c.surface_1)
        .shadow_sm()
        .child(header)
        .child(page)
}

fn share_panel(
    popup: &PopupController,
    form: &Rc<RefCell<Invite>>,
    people: &Rc<RefCell<Vec<Person>>>,
    size: gpui::Size<gpui::Pixels>,
) -> Div {
    let colors = styles::colors();
    let current = form.borrow();
    let copied = current.copied.clone();
    let label = if copied.get() {
        "Link Copied"
    } else {
        "Copy Link"
    };
    let email = Input::new()
        .r#type(InputType::Email)
        .auto_complete("off")
        .form("invite-people")
        .aria_label("Email address")
        .placeholder("Add people by email")
        .value(current.draft.clone())
        .w_full()
        .h(px(34.))
        .px_2()
        .rounded_md()
        .border_1()
        .border_color(colors.input_edge)
        .bg(colors.surface_1)
        .focus_visible(styles::search_focus)
        .on_value_change({
            let form = form.clone();
            move |value, _, window, _| {
                let mut form = form.borrow_mut();
                form.draft = value.clone();
                form.hint = "";
                window.refresh();
            }
        });
    let invite = Form::new()
        .id("invite-people")
        .no_validate(true)
        .w_full()
        .flex()
        .gap_2()
        .mt_1()
        .on_submit({
            let form = form.clone();
            let people = people.clone();
            move |_, window, cx| {
                form.borrow_mut()
                    .submit(&mut people.borrow_mut(), window, cx)
            }
        })
        .child(
            div()
                .debug_selector(|| "share-email".into())
                .flex_1()
                .min_w_0()
                .child(email),
        )
        .child(
            div().debug_selector(|| "share-invite".into()).child(
                styles::button(
                    Button::new()
                        .aria_label("Invite")
                        .r#type(ButtonType::Submit)
                        .form("invite-people"),
                    false,
                )
                .child("Invite"),
            ),
        );
    let done = popup_close(
        popup,
        "share-done",
        None,
        div()
            .id("share-done")
            .aria_label("Done")
            .debug_selector(|| "share-done".into())
            .h(px(34.))
            .px_3()
            .flex()
            .items_center()
            .rounded_md()
            .bg(colors.ink)
            .text_color(colors.paper)
            .focus_visible(styles::search_focus)
            .child("Done"),
    );
    let copy = Button::new()
        .aria_label(label)
        .h(px(34.))
        .px_3()
        .flex()
        .items_center()
        .rounded_md()
        .bg(colors.surface_2)
        .focus_visible(styles::search_focus)
        .hover(move |style| style.bg(colors.tint))
        .on_click(move |_, window, cx| copy_link(copied.clone(), window, cx))
        .child(label);
    div()
        .debug_selector(|| "share-panel".into())
        .w(px(416.).min((size.width - px(32.)).max(px(0.))))
        .max_h((size.height - px(32.)).max(px(0.)))
        .rounded_lg()
        .bg(colors.surface_2)
        .shadow_lg()
        .child(
            styles::stack()
                .id("share-scroll")
                .max_h((size.height - px(32.)).max(px(0.)))
                .overflow_y_scroll()
                .p_5()
                .child(popup_title(
                    popup,
                    TITLE,
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_lg()
                        .child(TITLE),
                ))
                .child(popup_description(
                    popup,
                    DESCRIPTION,
                    styles::hint().mt(px(-8.)).child(DESCRIPTION),
                ))
                .child(invite)
                .child(
                    div()
                        .id("invite-hint")
                        .role(Role::Status)
                        .aria_label(current.hint)
                        .a11y_synthetic_children(|tree| {
                            tree.parent_node().set_live(gpui::accesskit::Live::Polite);
                        })
                        .mt(px(-8.))
                        .min_h(px(20.))
                        .text_sm()
                        .text_color(colors.danger)
                        .child(current.hint),
                )
                .child(
                    styles::stack()
                        .id("share-people")
                        .role(Role::List)
                        .aria_label("People with access")
                        .flex_none()
                        .children(people.borrow().iter().map(person_row).collect::<Vec<_>>()),
                )
                .child(
                    styles::row()
                        .flex_none()
                        .mt_2()
                        .justify_end()
                        .child(div().debug_selector(|| "share-copy".into()).child(copy))
                        .child(done),
                ),
        )
}

impl Render for Share {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draft = self.form.clone();
        let feedback = self.form.clone();
        self.popup.configure(
            PopupOptions {
                dismissible: Some(self.form.borrow().draft.is_empty()),
                on_dismiss_attempt: Some(Rc::new(move |_| {
                    feedback.borrow_mut().hint = "Invite this person or clear the address first.";
                })),
                on_open_change: Some(Rc::new(move |open, details| {
                    log(format!(
                        "{} by {}",
                        if open { "Opened" } else { "Closed" },
                        details.reason.as_str()
                    ));
                    if !open {
                        *draft.borrow_mut() = Invite::default();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let c = styles::colors();
        let trigger = popup_trigger(
            &self.popup,
            "share".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some("Share".into()),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .debug_selector(|| "share-trigger".into())
                    .h(px(28.))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .border_color(c.ink)
                    .bg(c.surface_1)
                    .focus_visible(styles::search_focus)
                    .child("Share")
            },
        );
        let props = PopupContentProps::default();
        let backdrop = popup_backdrop(&self.popup, &props, |_| {
            div()
                .debug_selector(|| "share-backdrop".into())
                .size_full()
                .bg(hsla(0., 0., 0., 0.35))
                .into_any_element()
        });
        let popup = self.popup.clone();
        let form = self.form.clone();
        let people = self.people.clone();
        let size = window.viewport_size();
        let panel = popup_content(
            &self.popup,
            self.content.clone(),
            props,
            window,
            cx,
            move |_| share_panel(&popup, &form, &people, size),
        )
        .map(|panel| styles::centered_dialog(panel, window));
        div()
            .child(document(
                trigger,
                &self.people.borrow(),
                size.width >= px(360.),
            ))
            .child(backdrop)
            .children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-share", cx, |_, cx| Share {
        popup: create_popup(DIALOG_PRESET, None, None),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        people: Rc::new(RefCell::new(vec![
            Person {
                name: "Maya".into(),
                email: "maya@example.com".into(),
                access: None,
            },
            Person {
                name: "Sam".into(),
                email: "sam@example.com".into(),
                access: Some("edit"),
            },
            Person {
                name: "Priya".into(),
                email: "priya@example.com".into(),
                access: Some("view"),
            },
        ])),
        form: Default::default(),
    })
}
