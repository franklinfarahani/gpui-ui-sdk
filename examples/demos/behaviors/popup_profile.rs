// Adapted from UI SDK's popup-profile example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, IntoElement, Render, Role, Window, div, prelude::*,
    px, rgb,
};
use gpui_ui_sdk::{
    button::Button,
    platform::{Align, Side},
    popups::{
        HOVER_CARD_PRESET, PopupContentProps, PopupController, PopupOptions, PopupTriggerProps,
        create_popup, popup_arrow, popup_content, popup_description, popup_title, popup_trigger,
    },
};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Person {
    name: &'static str,
    initial: &'static str,
    role: &'static str,
    city: &'static str,
    hours: &'static str,
    color: u32,
}

const SAM: Person = Person {
    name: "Sam",
    initial: "S",
    role: "Events lead",
    city: "Lisbon",
    hours: "Online until 6 PM",
    color: 0x7cc4f8,
};
const PRIYA: Person = Person {
    name: "Priya",
    initial: "P",
    role: "Chef and menu planner",
    city: "Toronto",
    hours: "Away until Monday",
    color: 0xf59bb5,
};
const LEO: Person = Person {
    name: "Leo",
    initial: "L",
    role: "Finance",
    city: "Nairobi",
    hours: "Online now",
    color: 0x8fd694,
};

struct Entry {
    id: &'static str,
    person: Person,
    action: &'static str,
    item: &'static str,
    destination: &'static str,
    time: &'static str,
}

const ACTIVITY: [Entry; 4] = [
    Entry {
        id: "profile-sam-venue",
        person: SAM,
        action: "moved",
        item: "Venue booking",
        destination: "to Done",
        time: "10 min",
    },
    Entry {
        id: "profile-priya-tasting",
        person: PRIYA,
        action: "commented on",
        item: "Tasting menu",
        destination: "",
        time: "1 hr",
    },
    Entry {
        id: "profile-leo-budget",
        person: LEO,
        action: "updated",
        item: "Budget",
        destination: "",
        time: "3 hr",
    },
    Entry {
        id: "profile-sam-guests",
        person: SAM,
        action: "added",
        item: "Guest list",
        destination: "to Doing",
        time: "Yesterday",
    },
];

const PIN: &str =
    "M20 10c0 5-8 11-8 11S4 15 4 10a8 8 0 1 1 16 0ZM12 10m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0";
const CLOCK: &str = "M12 22a10 10 0 1 0 0-20a10 10 0 1 0 0 20ZM12 6v6l4 2";

struct ProfileFeed {
    popup: PopupController<Person>,
    panel: FocusHandle,
    triggers: [FocusHandle; 4],
}

fn avatar(person: Person, size: f32) -> Div {
    let c = styles::colors();
    div()
        .size(px(size))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(c.surface_1.blend(rgb(person.color).opacity(0.45)))
        .font_weight(FontWeight::SEMIBOLD)
        .child(person.initial)
}

fn profile_link(id: &'static str, person: Person) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .role(Role::Link)
        .aria_label(person.name)
        .debug_selector(move || id.into())
        .font_weight(FontWeight::SEMIBOLD)
        .underline()
        .cursor_pointer()
        .focus_visible(styles::search_focus)
        .child(person.name)
        .on_key_down(move |event, window, cx| {
            if event.keystroke.key == "enter"
                && !event.keystroke.modifiers.modified()
                && !window.default_prevented()
            {
                window.prevent_default();
                cx.stop_propagation();
                if !event.is_held {
                    open_profile(person);
                }
            }
        })
        .on_click(move |event, window, _| {
            if !window.default_prevented() && !matches!(event, gpui::ClickEvent::Keyboard(_)) {
                open_profile(person);
            }
        })
}

fn open_profile(person: Person) {
    log(format!("Open {}'s profile", person.name));
}

fn card(popup: &PopupController<Person>, person: Person) -> Div {
    let c = styles::colors();
    let message = styles::button(
        Button::new()
            .id("profile-send-message")
            .aria_label("Send Message")
            .on_click(move |_, _, _| log(format!("Message {}", person.name)))
            .render(|props, _, _, _| {
                props
                    .apply(div().child("Send Message"))
                    .debug_selector(|| "profile-send-message".into())
                    .focus_visible(styles::search_focus)
            }),
        false,
    )
    .w_full()
    .h(px(28.));
    div().child(
        styles::stack()
            .id("profile-card-data")
            .debug_selector(|| "profile-card".into())
            .w(px(256.))
            .p_4()
            .rounded_lg()
            .bg(c.surface_2)
            .text_color(c.ink)
            .shadow_lg()
            .role(Role::Group)
            .aria_label(person.name)
            .aria_description(person.role)
            .child(popup_arrow(popup, |_| {
                div()
                    .debug_selector(|| "profile-card-arrow".into())
                    .size(px(10.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c.surface_2)
                    .text_size(px(15.))
                    .line_height(px(10.))
                    .child("◆")
                    .into_any_element()
            }))
            .child(
                styles::row().gap_3().child(avatar(person, 40.)).child(
                    div()
                        .min_w_0()
                        .child(popup_title(
                            popup,
                            person.name,
                            div().font_weight(FontWeight::SEMIBOLD).child(person.name),
                        ))
                        .child(popup_description(
                            popup,
                            person.role,
                            div().text_sm().text_color(c.muted).child(person.role),
                        )),
                ),
            )
            .child(
                div()
                    .id("profile-facts")
                    .role(Role::List)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_sm()
                    .text_color(c.muted)
                    .children(
                        [(PIN, person.city), (CLOCK, person.hours)].map(|(icon, label)| {
                            styles::row()
                                .id(label)
                                .role(Role::ListItem)
                                .aria_label(label)
                                .child(styles::Icon(icon, 14.))
                                .child(label)
                        }),
                    ),
            )
            .child(message),
    )
}

impl Render for ProfileFeed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = styles::colors();
        let mut feed = styles::stack().id("profile-activity").role(Role::List);
        for (index, entry) in ACTIVITY.iter().enumerate() {
            let id = entry.id;
            let person = entry.person;
            let trigger = popup_trigger(
                &self.popup,
                id.into(),
                self.triggers[index].clone(),
                None,
                PopupTriggerProps {
                    label: Some(person.name.into()),
                    payload: Some(person),
                    ..Default::default()
                },
                window,
                cx,
                |_| profile_link(id, person),
            );
            feed = feed.child(
                styles::row()
                    .id(("profile-entry", index))
                    .role(Role::ListItem)
                    .items_start()
                    .gap_3()
                    .child(avatar(person, 28.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .min_w_0()
                            .flex_1()
                            .pt_1()
                            .text_sm()
                            .child(trigger)
                            .child(entry.action)
                            .child(div().font_weight(FontWeight::MEDIUM).child(entry.item))
                            .children((!entry.destination.is_empty()).then_some(entry.destination)),
                    )
                    .child(
                        div()
                            .pt_1()
                            .text_xs()
                            .text_color(c.muted)
                            .flex_none()
                            .child(entry.time),
                    ),
            );
        }
        let popup = self.popup.clone();
        let content = popup_content(
            &self.popup,
            self.panel.clone(),
            PopupContentProps {
                side: Some(Side::Right),
                align: Some(Align::Start),
                side_offset: Some(px(8.)),
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                state
                    .payload
                    .map_or_else(div, |person| card(&popup, person))
            },
        );
        styles::stack()
            .max_w(px(520.))
            .p_4()
            .rounded_lg()
            .bg(c.surface_1)
            .shadow_md()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Recent activity"),
            )
            .child(feed)
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let popup = create_popup(HOVER_CARD_PRESET, None, None);
        popup.configure(
            PopupOptions {
                delay: Some(Duration::from_millis(300)),
                close_delay: Some(Duration::from_millis(200)),
                ..Default::default()
            },
            window,
            cx,
        );
        ProfileFeed {
            popup,
            panel: cx.focus_handle(),
            triggers: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::{
        shared::LOGGED,
        tests::{click, focused, mount, nodes, press},
    };
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use gpui_ui_sdk::testing::settle;
    use std::time::Duration;

    fn tick(view: &mut VisualTestContext, ms: u64) {
        view.executor().advance_clock(Duration::from_millis(ms));
        settle(view);
    }

    fn hover(view: &mut VisualTestContext, selector: &'static str) {
        let bounds = view.debug_bounds(selector).unwrap();
        view.simulate_mouse_move(bounds.center(), None, Modifiers::none());
        view.run_until_parked();
    }

    #[gpui::test]
    fn profile_feed_preview_switches_people_and_message_keeps_it_open(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-profile", cx);
        assert_eq!(nodes("Link", view).len(), 4);
        hover(view, "profile-sam-venue");
        assert!(view.debug_bounds("profile-card").is_none());
        tick(view, 300);
        assert!(view.debug_bounds("profile-card-arrow").is_some());
        assert!(
            nodes("ListItem", view)
                .iter()
                .any(|row| row["label"] == "Lisbon")
        );

        hover(view, "profile-priya-tasting");
        tick(view, 300);
        let facts = nodes("ListItem", view);
        assert!(facts.iter().any(|row| row["label"] == "Toronto"));
        assert!(facts.iter().any(|row| row["label"] == "Away until Monday"));
        assert!(!facts.iter().any(|row| row["label"] == "Lisbon"));
        click("profile-send-message", view);
        settle(view);
        assert_eq!(LOGGED.take(), ["Message Priya"]);
        assert!(view.debug_bounds("profile-card").is_some());
        click("profile-leo-budget", view);
        assert_eq!(LOGGED.take(), ["Open Leo's profile"]);
    }

    #[gpui::test]
    fn profile_feed_link_and_card_keyboard_navigation(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-profile", cx);
        press("tab", view);
        tick(view, 300);
        assert_eq!(focused(view)["label"], "Sam");
        assert!(view.debug_bounds("profile-card").is_some());
        press("enter", view);
        assert_eq!(LOGGED.take(), ["Open Sam's profile"]);
        press("tab", view);
        settle(view);
        assert_eq!(
            focused(view)["label"],
            "Send Message",
            "{:?}",
            focused(view)
        );
        press("escape", view);
        settle(view);
        assert!(view.debug_bounds("profile-card").is_none());
        assert!(LOGGED.take().is_empty());
    }
}
