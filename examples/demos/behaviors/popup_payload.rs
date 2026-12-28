// Adapted from UI SDK's popup-payload example (Apache-2.0).
use crate::shared::{log, styles};
use gpui::{
    App, BoxShadow, Context, FocusHandle, FontWeight, IntoElement, PathBuilder, Render, Window,
    canvas, div, hsla, point, prelude::*, px,
};
use gpui_ui_sdk::popups::{
    POPOVER_PRESET, PopupContentProps, PopupController, PopupOptions, PopupTriggerProps,
    create_popup, popup_arrow, popup_content, popup_description, popup_title, popup_trigger,
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
struct Person {
    name: &'static str,
    role: &'static str,
    initials: &'static str,
    selector: &'static str,
}

const TEAM: [Person; 3] = [
    Person {
        name: "Hollis Grant",
        role: "Engineering",
        initials: "HG",
        selector: "team-hollis",
    },
    Person {
        name: "Inès Moreau",
        role: "Design",
        initials: "IM",
        selector: "team-ines",
    },
    Person {
        name: "Kofi Mensah",
        role: "Research",
        initials: "KM",
        selector: "team-kofi",
    },
];

struct TeamCard {
    popup: PopupController<Person>,
    triggers: [FocusHandle; 3],
    content: FocusHandle,
}

fn arrow() -> impl IntoElement {
    let colors = styles::colors();
    div()
        .debug_selector(|| "team-arrow".to_owned())
        .size(px(14.))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let at = bounds.center();
                    let diamond = [
                        point(at.x, bounds.top()),
                        point(bounds.right(), at.y),
                        point(at.x, bounds.bottom()),
                        point(bounds.left(), at.y),
                    ];
                    let mut fill = PathBuilder::fill();
                    fill.add_polygon(&diamond, true);
                    if let Ok(path) = fill.build() {
                        window.paint_path(path, colors.surface_2);
                    }
                    let mut stroke = PathBuilder::stroke(px(1.));
                    stroke.add_polygon(&diamond, true);
                    if let Ok(path) = stroke.build() {
                        window.paint_path(path, colors.line);
                    }
                },
            )
            .size_full(),
        )
}

impl Render for TeamCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let triggers = TEAM
            .into_iter()
            .zip(self.triggers.iter().cloned())
            .map(|(person, focus)| {
                popup_trigger(
                    &self.popup,
                    person.initials.into(),
                    focus,
                    None,
                    PopupTriggerProps {
                        label: Some(person.name.into()),
                        payload: Some(person),
                        ..Default::default()
                    },
                    window,
                    cx,
                    move |state| {
                        div()
                            .debug_selector(move || person.selector.to_owned())
                            .size(px(34.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(colors.ink)
                            .bg(if state.open {
                                colors.tint
                            } else {
                                colors.surface_1
                            })
                            .hover(move |button| button.bg(colors.tint))
                            .focus_visible(styles::search_focus)
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(person.initials)
                    },
                )
            })
            .collect::<Vec<_>>();
        let popup = self.popup.clone();
        let panel = popup_content(
            &self.popup,
            self.content.clone(),
            PopupContentProps {
                side_offset: Some(px(8.)),
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                div()
                    .debug_selector(|| "team-card".to_owned())
                    .w(px(192.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded(px(12.))
                    .bg(colors.surface_2)
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(0.), colors.line.into()).spread_radius(px(1.)),
                        BoxShadow::new(px(0.), px(9.), hsla(0., 0., 0.09, 0.16))
                            .blur_radius(px(11.))
                            .spread_radius(px(-6.)),
                    ])
                    .child(popup_arrow(&popup, |_| arrow().into_any_element()))
                    .when_some(state.payload, |panel, person| {
                        panel
                            .child(popup_title(
                                &popup,
                                person.name,
                                div().font_weight(FontWeight::SEMIBOLD).child(person.name),
                            ))
                            .child(popup_description(
                                &popup,
                                person.role,
                                styles::hint().child(person.role),
                            ))
                    })
            },
        );
        div()
            .child(styles::row().children(triggers))
            .children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let popup = create_popup(POPOVER_PRESET, None, None);
        popup.configure(
            PopupOptions {
                #[cfg(test)]
                on_open_change: Some(Rc::new(|open, _| {
                    tests::OPEN_CHANGES.with(|changes| changes.borrow_mut().push(open));
                })),
                on_payload_change: Some(Rc::new(|person: Option<&Person>, details| {
                    if let Some(person) = person {
                        log(format!("{}, by {}", person.name, details.reason.as_str()));
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        TeamCard {
            popup,
            triggers: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            content: cx.focus_handle(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        shared::LOGGED,
        tests::{click, mount, nodes},
    };
    use gpui::TestAppContext;
    use gpui_ui_sdk::testing::settle;

    thread_local! {
        pub(super) static OPEN_CHANGES: std::cell::RefCell<Vec<bool>> = const {
            std::cell::RefCell::new(Vec::new())
        };
    }

    #[gpui::test]
    fn team_card_switches_payload_and_anchor_without_closing(cx: &mut TestAppContext) {
        OPEN_CHANGES.take();
        let view = mount("behaviors/popup-payload", cx);
        assert!(view.debug_bounds("team-card").is_none());
        let mut previous = None;
        for person in TEAM {
            click(person.selector, view);
            settle(view);
            let card = view.debug_bounds("team-card").unwrap();
            let trigger = view.debug_bounds(person.selector).unwrap();
            let arrow = view.debug_bounds("team-arrow").unwrap();
            assert_eq!(
                card.top() - trigger.bottom(),
                px(8.),
                "{card:?} {trigger:?} {arrow:?}"
            );
            assert!((arrow.center().x - trigger.center().x).abs() <= px(1.));
            if let Some(x) = previous {
                assert!(card.origin.x > x);
            }
            previous = Some(card.origin.x);

            let dialogs = nodes("Dialog", view);
            assert_eq!(dialogs.len(), 1);
            assert_eq!(dialogs[0]["label"], person.name);
            assert_eq!(dialogs[0]["description"], person.role);
            let buttons = nodes("Button", view);
            for member in TEAM {
                let trigger = buttons
                    .iter()
                    .find(|node| node["label"] == member.name)
                    .unwrap();
                assert_eq!(trigger["expanded"], member == person);
            }
        }
        assert_eq!(
            LOGGED.take(),
            [
                "Hollis Grant, by trigger-press",
                "Inès Moreau, by trigger-press",
                "Kofi Mensah, by trigger-press",
            ],
        );
        assert_eq!(OPEN_CHANGES.take(), [true]);
        click("team-kofi", view);
        settle(view);
        assert!(view.debug_bounds("team-card").is_none());
        assert!(LOGGED.take().is_empty());
        assert_eq!(OPEN_CHANGES.take(), [false]);
    }
}
