// Adapted from UI SDK's typeahead-contacts example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Div, FocusHandle, KeyDownEvent, Render, ScrollHandle, SharedString, Stateful,
    Subscription, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{
        RovingFocus, RovingFocusItem, RovingFocusKey, RovingFocusOptions, create_roving_focus,
    },
    kernel::{Parts, commit},
    text::{Typeahead, create_typeahead, is_typeahead_key},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const PEOPLE: &[(&str, &str)] = &[
    ("Ada Brooks", "Design"),
    ("Ana Flores", "Sales"),
    ("Ana Ruiz", "Support"),
    ("Dana Kim", "Finance"),
    ("Dev Patel", "Engineering"),
    ("Jo Martin", "Design"),
    ("Jon Reyes", "Engineering"),
    ("Jonas Weber", "Sales"),
    ("Lea Moreau", "Support"),
    ("Liam Shaw", "Engineering"),
    ("Mia Tanaka", "Finance"),
    ("Mo Haddad", "Design"),
    ("Sara Lund", "Sales"),
    ("Sofia Costa", "Engineering"),
];
const SECTIONS: &[&str] = &["A", "D", "J", "L", "M", "S"];

struct Person {
    name: &'static str,
    team: &'static str,
    section: usize,
}

struct Invitees {
    invited: Vec<&'static str>,
    roving: RovingFocus<Person>,
    _bindings: Vec<Subscription>,
    typeahead: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
    scroll: ScrollHandle,
}

impl Invitees {
    fn toggle(&mut self, name: &'static str, cx: &mut Context<Self>) {
        if let Some(index) = self.invited.iter().position(|person| *person == name) {
            self.invited.remove(index);
        } else {
            self.invited.push(name);
        }
        cx.notify();
    }

    fn keydown(
        &mut self,
        event: &KeyDownEvent,
        focused: &FocusHandle,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.roving.items();
        if let Some(moved) = self.roving.keydown(event, focused, false, window, cx) {
            if let Some(item) = items.iter().find(|item| item.key == moved.key) {
                self.scroll.scroll_to_item(item.props.section);
            }
            cx.notify();
            return;
        }

        let now = (self.elapsed)();
        let key = &event.keystroke;
        if key.key == "enter" || (key.key == "space" && !self.typeahead.active(now)) {
            window.prevent_default();
            cx.stop_propagation();
            self.toggle(name, cx);
            return;
        }
        if !is_typeahead_key(event) {
            return;
        }

        let glyph = key.key_char.as_deref().unwrap_or(&key.key);
        let character = if glyph == "space" {
            ' '
        } else {
            glyph
                .chars()
                .next()
                .expect("a typeahead key has a character")
        };
        window.prevent_default();
        cx.stop_propagation();
        // The pinned label reads the adjacent visible name and team spans.
        // Initials and the check mark are decorative.
        let labels: Vec<_> = items
            .iter()
            .map(|item| format!("{}{}", item.props.name, item.props.team))
            .collect();
        let current = items.iter().position(|item| item.el.focus() == focused);
        if let Some(next) = self.typeahead.search(&labels, current, character, now) {
            let item = &items[next];
            self.roving.focus(Some(item.key.clone()), window, cx);
            self.scroll.scroll_to_item(item.props.section);
            cx.notify();
        }
    }

    fn row(&self, item: &RovingFocusItem<Person>, cx: &Context<Self>) -> Stateful<Div> {
        let Person { name, team, .. } = *item.props;
        let initials: String = name
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .collect();
        let invited = self.invited.contains(&name);
        let stop = self.roving.tab_index(item) == 0;
        let focus = item.el.focus().clone();
        let colors = styles::colors();
        div()
            .id(name)
            .debug_selector(move || name.into())
            .track_focus(&focus.clone().tab_stop(stop))
            .tab_stop(stop)
            .role(gpui::Role::ListBoxOption)
            .aria_label(name)
            .aria_description(team)
            .aria_selected(invited)
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .border_1()
            .border_color(gpui::transparent_black())
            .focus(|row| row.bg(colors.tint).border_color(colors.ink))
            .child(
                div()
                    .w(px(28.))
                    .h(px(28.))
                    .rounded_full()
                    .bg(colors.tint)
                    .when(invited, |avatar| {
                        avatar.bg(colors.ink).text_color(colors.paper)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .child(initials),
            )
            .child(div().flex_1().min_w(px(0.)).truncate().child(name))
            .child(styles::hint().child(team))
            .when(invited, |row| row.child(styles::check_icon()))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.roving.focus(Some(name.into()), window, cx);
                this.toggle(name, cx);
            }))
            .on_key_down(cx.listener(move |this, event, window, cx| {
                this.keydown(event, &focus, name, window, cx);
            }))
    }
}

impl Render for Invitees {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        self.roving.check();
        let items = self.roving.items();
        let sections = SECTIONS.iter().enumerate().map(|(index, &letter)| {
            let rows = items.iter().filter(|item| item.props.section == index);
            div()
                .id(letter)
                .role(gpui::Role::Group)
                .aria_label(letter)
                .child(
                    styles::hint()
                        .id("section-letter")
                        .role(gpui::Role::Heading)
                        .aria_label(letter)
                        .px_2()
                        .py_1()
                        .child(letter),
                )
                .children(rows.map(|item| self.row(item, cx)))
        });
        let count = format!("{} invited", self.invited.len());
        let count = div()
            .id("invitees-count")
            .role(gpui::Role::Status)
            .aria_label(count.clone())
            .child(count);
        styles::stack()
            .child(
                styles::row()
                    .justify_between()
                    .child("Invite to Planning")
                    .child(count),
            )
            .child(
                div()
                    .id("invitees-list")
                    .role(gpui::Role::ListBox)
                    .aria_label("Invite to Planning")
                    .a11y_synthetic_children(|tree| tree.parent_node().set_multiselectable())
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .max_h(px(220.))
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .children(sections),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let stop = Rc::new(RefCell::new(None::<SharedString>));
        let current = stop.clone();
        let roving = create_roving_focus(RovingFocusOptions::new(
            "person",
            RovingFocusKey {
                get: Rc::new(move || current.borrow().clone()),
                set: Rc::new(move |key| {
                    stop.replace(key);
                }),
            },
        ));
        let parts = Parts::default();
        let bindings = PEOPLE
            .iter()
            .map(|&(name, team)| {
                let section = SECTIONS
                    .iter()
                    .position(|letter| name.starts_with(*letter))
                    .unwrap();
                let part = parts.ensure("person", &name.into(), cx);
                commit(
                    &part,
                    Rc::new(Person {
                        name,
                        team,
                        section,
                    }),
                );
                roving.bind(part, window, cx)
            })
            .collect();
        let executor = cx.background_executor().clone();
        let start = executor.now();
        Invitees {
            invited: vec!["Ana Flores", "Jon Reyes"],
            roving,
            _bindings: bindings,
            typeahead: create_typeahead(None),
            elapsed: Box::new(move || executor.now().duration_since(start)),
            scroll: ScrollHandle::new(),
        }
    })
}
