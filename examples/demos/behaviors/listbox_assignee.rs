// Adapted from UI SDK's listbox-assignee example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, Render, Role, SharedString, WeakEntity, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    kernel::{ChangeReason, InputEvent},
    lists::{ListItem, ListboxBehavior, ListboxBehaviorOptions, ListboxOption, create_listbox},
    platform::Align,
    popups::{
        POPOVER_PRESET, PopupChangeOptions, PopupContentProps, PopupController, PopupFocusTarget,
        PopupTriggerProps, create_popup, popup_content, popup_trigger,
    },
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy)]
struct Person {
    key: &'static str,
    name: &'static str,
    team: &'static str,
    color: u32,
    away: bool,
}

const MAYA: Person = Person {
    key: "maya",
    name: "Maya",
    team: "Product",
    color: 0xf7a660,
    away: false,
};

const PEOPLE: [Person; 6] = [
    Person {
        key: "amara",
        name: "Amara",
        team: "Design",
        color: 0xf5c542,
        away: false,
    },
    Person {
        key: "ben",
        name: "Ben",
        team: "Finance",
        color: 0x7cc4f8,
        away: false,
    },
    Person {
        key: "chidi",
        name: "Chidi",
        team: "Support",
        color: 0xf59bb5,
        away: true,
    },
    Person {
        key: "elena",
        name: "Elena",
        team: "Sales",
        color: 0x8fd694,
        away: false,
    },
    Person {
        key: "mateo",
        name: "Mateo",
        team: "Design",
        color: 0xc3a6f5,
        away: false,
    },
    MAYA,
];

struct Picker {
    popup: PopupController,
    trigger: FocusHandle,
    panel: FocusHandle,
    selected: Person,
    choices: Option<Entity<Choices>>,
}

struct Choice {
    person: Person,
    option: ListboxOption,
    focus: FocusHandle,
}

struct Choices {
    owner: WeakEntity<Picker>,
    list: Entity<ListboxBehavior>,
    highlighted: Rc<RefCell<Option<SharedString>>>,
    rows: Vec<Choice>,
    selected: &'static str,
}

impl Choices {
    fn new(
        owner: WeakEntity<Picker>,
        selected: Person,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let highlighted = Rc::default();
        let list = create_listbox(
            "assignee-picker",
            ListboxBehaviorOptions {
                key: Rc::clone(&highlighted),
                ..Default::default()
            },
            cx,
        );
        let rows = PEOPLE
            .into_iter()
            .map(|person| {
                let option = ListboxOption {
                    key: person.key.into(),
                    props: ListItem::new(person.key, person.name).disabled(person.away),
                };
                let focus = cx.focus_handle();
                list.update(cx, |list, cx| {
                    list.bind(option.clone(), focus.clone(), window, cx)
                });
                Choice {
                    person,
                    option,
                    focus,
                }
            })
            .collect();
        // Paint the popup's initial focus target on its first frame.
        highlighted.replace(Some(selected.key.into()));
        cx.observe(&list, |_, _, cx| cx.notify()).detach();
        Self {
            owner,
            list,
            highlighted,
            rows,
            selected: selected.key,
        }
    }

    fn selected_focus(&self) -> Option<FocusHandle> {
        self.rows
            .iter()
            .find(|row| row.person.key == self.selected)
            .map(|row| row.focus.clone())
    }

    fn choose(
        &self,
        person: Person,
        event: InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if person.away {
            return;
        }
        _ = self.owner.update(cx, |picker, cx| {
            picker.selected = person;
            picker.popup.close(
                PopupChangeOptions {
                    reason: Some(ChangeReason::ItemPress),
                    event: Some(event),
                },
                None,
                window,
                cx,
            );
            cx.notify();
        });
    }
}

impl Render for Choices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        styles::stack()
            .id("assignee-picker")
            .role(Role::ListBox)
            .aria_label("Teammates")
            .gap(px(2.))
            .on_key_down(cx.listener(|this, event, window, cx| {
                if this
                    .list
                    .update(cx, |list, cx| list.keydown(event, window, cx))
                    .is_some()
                {
                    cx.stop_propagation();
                    return;
                }
                if matches!(event.keystroke.key.as_str(), "enter" | "space")
                    && let Some(person) = PEOPLE
                        .into_iter()
                        .find(|person| this.highlighted.borrow().as_deref() == Some(person.key))
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.choose(person, InputEvent::Key(event.clone()), window, cx);
                }
            }))
            .children(self.rows.iter().map(|choice| {
                let person = choice.person;
                let attrs = self.list.read(cx).attrs(&choice.option);
                let selected = self.selected == person.key;
                styles::row()
                    .id(person.key)
                    .debug_selector(move || format!("assignee-{}", person.key))
                    .role(Role::ListBoxOption)
                    .aria_label(person.name)
                    .aria_selected(selected)
                    .track_focus(&choice.focus)
                    .tab_stop(false)
                    .h(px(32.))
                    .px_2()
                    .rounded_md()
                    .map(|row| styles::search_option(row, attrs.active_descendant))
                    .when(attrs.disabled, |row| {
                        row.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                            .text_color(colors.muted)
                            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                                window.prevent_default()
                            })
                    })
                    .when(!attrs.disabled, |row| {
                        row.on_mouse_move(cx.listener(
                            move |this, event: &gpui::MouseMoveEvent, window, cx| {
                                if !window.last_input_was_touch()
                                    && this.highlighted.borrow().as_deref() != Some(person.key)
                                {
                                    this.list.update(cx, |list, cx| {
                                        list.highlight(
                                            Some(person.key.into()),
                                            Some(InputEvent::MouseMove(event.clone())),
                                            window,
                                            cx,
                                        )
                                    });
                                }
                            },
                        ))
                        .on_click(cx.listener(
                            move |this, event: &gpui::ClickEvent, window, cx| {
                                this.choose(person, InputEvent::Click(event.clone()), window, cx)
                            },
                        ))
                    })
                    .child(face(person).when(person.away, |face| face.opacity(0.5)))
                    .child(person.name)
                    .child(styles::hint().ml_auto().text_xs().child(if person.away {
                        "Away"
                    } else {
                        person.team
                    }))
                    .child(
                        div()
                            .w(px(14.))
                            .when(selected, |mark| mark.child(styles::check_icon())),
                    )
            }))
    }
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let trigger = popup_trigger(
            &self.popup,
            "assignee".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some(format!("Assignee, {}", self.selected.name).into()),
                ..Default::default()
            },
            window,
            cx,
            |_| trigger_body(self.selected),
        );
        if self.popup.is_open() {
            self.choices.get_or_insert_with(|| {
                let owner = cx.weak_entity();
                cx.new(|cx| Choices::new(owner, self.selected, window, cx))
            });
        } else {
            self.choices = None;
        }
        let choices = self.choices.clone();
        let focus = choices
            .as_ref()
            .and_then(|choices| choices.read(cx).selected_focus())
            .map(PopupFocusTarget::Handle)
            .unwrap_or_default();
        let panel = popup_content(
            &self.popup,
            self.panel.clone(),
            PopupContentProps {
                label: Some("Assign to".into()),
                align: Some(Align::Start),
                initial_focus: focus,
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                let colors = styles::colors();
                div()
                    .w(px(192.))
                    .p(px(5.))
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .bg(colors.surface_1)
                    .children(choices.clone())
            },
        );
        card(trigger).children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-assignee", cx, |_, cx| Picker {
        popup: create_popup(POPOVER_PRESET, None, None),
        trigger: cx.focus_handle().tab_stop(true),
        panel: cx.focus_handle(),
        selected: MAYA,
        choices: None,
    })
}

fn face(person: Person) -> gpui::Div {
    let colors = styles::colors();
    div()
        .size(px(20.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(colors
            .surface_1
            .blend(gpui::rgb(person.color).opacity(0.55)))
        .text_color(colors.ink)
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(person.name.chars().next().unwrap().to_string())
}

fn trigger_body(person: Person) -> gpui::Div {
    let colors = styles::colors();
    styles::row()
        .h(px(28.))
        .px_2()
        .rounded_md()
        .bg(colors.surface_1)
        .focus_visible(styles::search_focus)
        .child(face(person))
        .child(person.name)
        .child(
            div()
                .text_color(colors.muted)
                .child(styles::Icon("m8 9 4-4 4 4m-8 6 4 4 4-4", 14.)),
        )
}

fn card(trigger: impl IntoElement) -> gpui::Div {
    let colors = styles::colors();
    let fact = |term: &'static str, value: gpui::AnyElement| {
        styles::row()
            .gap_4()
            .min_h(px(24.))
            .child(
                div()
                    .id(format!("task-term-{term}"))
                    .role(gpui::Role::Term)
                    .aria_label(term)
                    .w(px(64.))
                    .flex_none()
                    .text_color(colors.muted)
                    .child(term),
            )
            .child(
                div()
                    .id(format!("task-fact-{term}"))
                    .role(gpui::Role::Definition)
                    .flex()
                    .min_w_0()
                    .flex_1()
                    .child(value),
            )
    };
    styles::stack()
        .w_full()
        .min_h(px(320.))
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(colors.surface_1)
        .text_size(px(13.))
        .shadow(vec![
            gpui::BoxShadow::new(px(0.), px(0.), colors.line.into()).spread_radius(px(1.)),
            gpui::BoxShadow::new(px(0.), px(1.), gpui::hsla(0., 0.09, 0.09, 0.05))
                .blur_radius(px(1.)),
        ])
        .child(
            div()
                .text_size(px(14.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child("Plan the spring picnic"),
        )
        .child(
            styles::stack()
                .id("task-details")
                .role(gpui::Role::DescriptionList)
                .gap_2()
                .child(fact("Assignee", trigger.into_any_element()))
                .child(fact("Due", div().child("Friday").into_any_element()))
                .child(fact("Status", div().child("In progress").into_any_element())),
        )
        .child(
            div().child("Book the pavilion by the lake, order lunch for twenty, and send the invite to the whole team."),
        )
        .child(
            styles::hint()
                .mt_auto()
                .pt_3()
                .border_t_1()
                .border_color(colors.line_faint)
                .text_size(px(12.))
                .child("Added by Elena on Monday"),
        )
}
