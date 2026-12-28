// Adapted from UI SDK's virtualizer-contacts example (Apache-2.0).
use super::{
    spatial_examples,
    virtualizer_names::{ENDINGS, FIRST, LAST, TEAMS},
};
use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Render, Role, ScrollHandle, Subscription, Window,
    canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, create_roving_focus},
    kernel::{Parts, commit},
    lists::{VirtualAlign, Virtualizer, VirtualizerOptions, create_virtualizer},
    platform::{AnnounceOptions, announce},
};
use std::{cell::Cell, rc::Rc};

const ROW: f32 = 48.;
const HEADING: f32 = 28.;
const SURNAMES: usize = LAST.len() * ENDINGS.len();
const TOTAL: usize = FIRST.len() * SURNAMES;

#[derive(Clone, Copy)]
struct Entry {
    letter: char,
    position: Option<usize>,
}

fn entries() -> Vec<Entry> {
    let mut rows = Vec::with_capacity(TOTAL + 26);
    let mut previous = None;
    for (row, first) in FIRST.iter().enumerate() {
        let letter = first.chars().next().unwrap();
        if previous != Some(letter) {
            rows.push(Entry {
                letter,
                position: None,
            });
            previous = Some(letter);
        }
        rows.extend((0..SURNAMES).map(|column| Entry {
            letter,
            position: Some(row * SURNAMES + column),
        }));
    }
    rows
}

// Format only mounted contacts. Both surname fragments are in collation order.
fn name(position: usize) -> String {
    format!(
        "{} {}{}",
        FIRST[position / SURNAMES],
        LAST[position % SURNAMES / ENDINGS.len()],
        ENDINGS[position % ENDINGS.len()]
    )
}

struct Phonebook {
    entries: Rc<Vec<Entry>>,
    headings: Vec<usize>,
    active: Rc<Cell<Option<usize>>>,
    selected: Option<usize>,
    list: Entity<Virtualizer>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    rail: RovingFocus<usize>,
    dragging: Rc<Cell<bool>>,
    _subscriptions: Vec<Subscription>,
}

impl Phonebook {
    fn top(&self, cx: &App) -> usize {
        let offset = -f64::from(self.scroll.offset().y);
        self.list
            .read(cx)
            .items()
            .iter()
            .find(|item| item.start + item.size > offset)
            .map_or(0, |item| item.index)
    }

    fn activate(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.active.replace(Some(index)) != Some(index) {
            self.list.update(cx, |list, cx| list.refresh(cx));
        }
        cx.notify();
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = Some(index);
        self.activate(index, cx);
    }

    fn jump(&mut self, group: usize, cx: &mut Context<Self>) {
        let heading = self.headings[group];
        self.activate(heading + 1, cx);
        self.list.update(cx, |list, cx| {
            list.scroll_to_index(heading, VirtualAlign::Start, cx)
        });
    }

    fn announce_group(&self, group: usize, window: &Window, cx: &mut App) {
        let heading = self.headings[group];
        let letter = self.entries[heading].letter;
        let count = self
            .headings
            .get(group + 1)
            .copied()
            .unwrap_or(self.entries.len())
            - heading
            - 1;
        announce(
            format!("{count} contacts under {letter}"),
            AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        );
    }

    fn step(&self, from: usize, delta: isize) -> usize {
        let mut index = from;
        for _ in 0..delta.unsigned_abs() {
            loop {
                let Some(next) = index
                    .checked_add_signed(delta.signum())
                    .filter(|&i| i < self.entries.len())
                else {
                    return if self.entries[index].position.is_some() {
                        index
                    } else {
                        from
                    };
                };
                index = next;
                if self.entries[index].position.is_some() {
                    break;
                }
            }
        }
        index
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let m = stroke.modifiers;
        if m.alt || m.control || m.platform || window.default_prevented() {
            return;
        }
        let current = self.active.get().unwrap_or(1);
        let page = ((f32::from(self.scroll.bounds().size.height) / ROW) as isize - 1).max(1);
        let next = match stroke.key.as_str() {
            "up" => Some(self.step(current, -1)),
            "down" => Some(self.step(current, 1)),
            "pageup" => Some(self.step(current, -page)),
            "pagedown" => Some(self.step(current, page)),
            "end" => Some(self.entries.len() - 1),
            "home" => {
                self.jump(0, cx);
                None
            }
            "space" | "enter" => {
                self.choose(current, cx);
                None
            }
            key if key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() => {
                let letter = char::from(key.as_bytes()[0]).to_ascii_uppercase();
                let Some(group) = self
                    .headings
                    .iter()
                    .position(|&index| self.entries[index].letter == letter)
                else {
                    return;
                };
                self.jump(group, cx);
                None
            }
            _ => return,
        };
        if let Some(index) = next {
            self.activate(index, cx);
            self.list.update(cx, |list, cx| {
                list.scroll_to_index(index, VirtualAlign::Auto, cx)
            });
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn row(
        &self,
        index: usize,
        window: &Window,
        owner: gpui::WeakEntity<Self>,
    ) -> gpui::AnyElement {
        let colors = styles::colors();
        let entry = self.entries[index];
        let Some(position) = entry.position else {
            return styles::hint()
                .flex()
                .items_center()
                .h(px(HEADING))
                .px_4()
                .bg(colors.tint)
                .child(entry.letter.to_string())
                .into_any_element();
        };
        let label = name(position);
        let initial = LAST[position % SURNAMES / ENDINGS.len()]
            .chars()
            .next()
            .unwrap();
        let debug = format!("contact-{label}");
        let active = self.active.get() == Some(index);
        let selected = self.selected == Some(index);
        let hue = (position * 47 % 360) as f32 / 360.;
        let dark = colors.paper.r < 0.5;
        styles::row()
            .id(("person", position))
            .debug_selector(move || debug)
            .role(Role::ListBoxOption)
            .aria_label(label.clone())
            .aria_description(TEAMS[position * 7 % TEAMS.len()])
            .aria_position_in_set(position + 1)
            .aria_size_of_set(TOTAL)
            .aria_selected(selected)
            .when(active, |row| row.aria_active_descendant())
            .h(px(ROW))
            .pl(px(14.))
            .pr_2()
            .gap_3()
            .border_l_2()
            .border_color(gpui::transparent_black())
            .when(!selected, |row| row.hover(move |s| s.bg(colors.tint)))
            .when(active && self.focus.is_focused(window), |row| {
                row.bg(colors.tint).border_color(colors.ink)
            })
            .when(selected, |row| row.bg(colors.option_fill))
            .child(
                div()
                    .size(px(32.))
                    .rounded_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::hsla(hue, 0.54, if dark { 0.24 } else { 0.90 }, 1.))
                    .text_color(gpui::hsla(hue, 0.45, if dark { 0.88 } else { 0.24 }, 1.))
                    .text_xs()
                    .child(format!("{}{initial}", entry.letter)),
            )
            .child(
                styles::stack()
                    .flex_1()
                    .min_w_0()
                    .gap_0()
                    .line_height(px(18.))
                    .child(div().truncate().child(label))
                    .child(
                        styles::hint()
                            .truncate()
                            .child(TEAMS[position * 7 % TEAMS.len()]),
                    ),
            )
            .on_click(move |_, window, cx| {
                let _ = owner.update(cx, |this, cx| {
                    this.focus.focus(window, cx);
                    this.choose(index, cx);
                });
            })
            .into_any_element()
    }

    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let current = self.entries[self.top(cx)].letter;
        let count = self.headings.len();
        let bounds = Rc::new(Cell::new(gpui::Bounds::<gpui::Pixels>::default()));
        let measured = bounds.clone();
        let at = move |y| {
            let rail = bounds.get();
            let ratio = (y - rail.top()) / rail.size.height;
            ((ratio * count as f32) as usize).min(count - 1)
        };
        let down = at.clone();
        let owner = cx.weak_entity();
        let dragging = self.dragging.clone();
        styles::stack()
            .id("alphabet")
            .relative()
            .role(Role::Toolbar)
            .aria_label("Jump to letter")
            .a11y_synthetic_children(|tree| {
                tree.parent_node()
                    .set_orientation(gpui::accesskit::Orientation::Vertical)
            })
            .flex_none()
            .w(px(24.))
            .h_full()
            .gap_0()
            .border_l_1()
            .border_color(colors.line_faint)
            .capture_any_mouse_down(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if event.button == MouseButton::Left {
                        this.dragging.set(true);
                        this.jump(down(event.position.y), cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }),
            )
            .children(self.rail.items().into_iter().map(|item| {
                let group = *item.props;
                let letter = self.entries[self.headings[group]].letter;
                spatial_examples::button(
                    &self.rail,
                    &item,
                    cx,
                    |_, _| {},
                    move |this: &mut Self, window, cx| {
                        this.jump(group, cx);
                        this.announce_group(group, window, cx);
                    },
                )
                .debug_selector(move || format!("jump-{letter}"))
                .aria_label(format!("Jump to {letter}"))
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.))
                .line_height(px(10.))
                .text_color(colors.muted)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .hover(move |s| s.text_color(colors.ink))
                .when(letter == current, |button| {
                    button
                        .a11y_synthetic_children(|tree| {
                            tree.parent_node()
                                .set_aria_current(gpui::accesskit::AriaCurrent::True)
                        })
                        .bg(colors.tint)
                        .text_color(colors.ink)
                })
                .focus_visible(move |s| s.bg(colors.ink).text_color(colors.paper))
                .child(letter.to_string())
            }))
            // Track a drag that began on the rail even outside its bounds.
            .child(
                canvas(
                    move |bounds, _, _| measured.set(bounds),
                    move |_, (), window, _| {
                        let moving = dragging.clone();
                        let moved = owner.clone();
                        let group_at = at.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if !phase.capture() || !moving.get() {
                                return;
                            }
                            if event.pressed_button != Some(MouseButton::Left) {
                                moving.set(false);
                                return;
                            }
                            let _ = moved
                                .update(cx, |this, cx| this.jump(group_at(event.position.y), cx));
                            cx.stop_propagation();
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                            if phase.capture()
                                && event.button == MouseButton::Left
                                && dragging.replace(false)
                            {
                                let _ = owner.update(cx, |this, cx| {
                                    this.announce_group(at(event.position.y), window, cx)
                                });
                                cx.stop_propagation();
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
    }
}

impl Render for Phonebook {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let status = self
            .selected
            .and_then(|index| self.entries[index].position)
            .map(name)
            .unwrap_or_else(|| format!("{},{:03} people", TOTAL / 1000, TOTAL % 1000));
        styles::stack()
            .h(px(320.))
            .gap_0()
            .rounded_lg()
            .overflow_hidden()
            .bg(colors.surface_1)
            .border_1()
            .border_color(colors.line)
            .child(
                styles::row()
                    .h(px(44.))
                    .flex_none()
                    .px_4()
                    .justify_between()
                    .border_b_1()
                    .border_color(colors.line_faint)
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Contacts"),
                    )
                    .child(
                        styles::hint()
                            .id("summary")
                            .role(Role::Status)
                            .aria_label(status.clone())
                            .truncate()
                            .child(status),
                    ),
            )
            .child(
                styles::row()
                    .flex_1()
                    .min_h_0()
                    .gap_0()
                    .child(
                        div()
                            .id("virtual-workbench")
                            .debug_selector(|| "virtual-workbench".into())
                            .role(Role::ListBox)
                            .aria_label("Contacts")
                            .aria_size_of_set(TOTAL)
                            .track_focus(&self.focus)
                            .tab_stop(true)
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .border_2()
                            .border_color(gpui::transparent_black())
                            .focus_visible(move |s| s.border_color(colors.ink))
                            .capture_any_mouse_down(cx.listener(
                                |this, event: &MouseDownEvent, window, cx| {
                                    if event.button == MouseButton::Left {
                                        this.focus.focus(window, cx);
                                        window.prevent_default();
                                    }
                                },
                            ))
                            .on_key_down(cx.listener(Self::key))
                            .child(self.list.clone()),
                    )
                    .child(self.rail(cx)),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx: &mut Context<Phonebook>| {
        let entries = Rc::new(entries());
        let headings: Vec<_> = entries
            .iter()
            .enumerate()
            .filter_map(|(i, row)| row.position.is_none().then_some(i))
            .collect();
        let active = Rc::new(Cell::new(None));
        let keep = active.clone();
        let estimates = entries.clone();
        let count = entries.len();
        let owner = cx.weak_entity();
        let list = create_virtualizer(
            VirtualizerOptions {
                count: Box::new(move || count),
                estimate: Box::new(move |index| {
                    f64::from(if estimates[index].position.is_some() {
                        ROW
                    } else {
                        HEADING
                    })
                }),
                keep: Some(Box::new(move || keep.get().into_iter().collect())),
                ..Default::default()
            },
            move |item, window, cx| {
                let Some(view) = owner.upgrade() else {
                    return div().into_any_element();
                };
                view.read(cx).row(item.index, window, owner.clone())
            },
            cx,
        );
        // The named listbox owns keyboard navigation. Leave its nested
        // virtual scrollport out of the tab order.
        let _ = list.read(cx).focus_handle(cx).tab_stop(false);
        let scroll = ScrollHandle::new();
        list.update(cx, |list, cx| list.connect(scroll.clone(), cx));
        let focus = cx.focus_handle().tab_stop(true);
        let owner = cx.weak_entity();
        let mut subscriptions = vec![
            Virtualizer::subscribe(
                &list,
                move |cx| {
                    let _ = owner.update(cx, |_, cx| cx.notify());
                },
                cx,
            ),
            cx.on_focus_in(&focus, window, |this, _, cx| {
                if this.active.get().is_none() {
                    let top = this.top(cx);
                    this.activate(top + usize::from(this.entries[top].position.is_none()), cx);
                }
            }),
        ];
        let rail = create_roving_focus(spatial_examples::options("jump"));
        let parts = Parts::default();
        parts.begin_frame();
        for (group, &index) in headings.iter().enumerate() {
            let key = entries[index].letter.to_string().into();
            let part = parts.join("jump", &key, cx.entity_id(), cx);
            commit(&part, Rc::new(group));
            subscriptions.push(rail.bind(part, window, cx));
        }
        rail.check();
        Phonebook {
            entries,
            headings,
            active,
            selected: None,
            list,
            scroll,
            focus,
            rail,
            dragging: Rc::new(Cell::new(false)),
            _subscriptions: subscriptions,
        }
    })
}
