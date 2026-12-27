use super::typeahead_data::*;
use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, ScrollHandle, Window, div, prelude::*, px};
use gpui_ui_sdk::text::{Typeahead, create_typeahead, is_typeahead_key};
use std::time::Duration;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Contact,
    Files,
    FruitRoving,
    FruitVirtual,
    Edit,
}

impl Example {
    fn rows(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Contact => CONTACTS,
            Self::Files => FILES,
            Self::FruitRoving | Self::FruitVirtual => FRUIT,
            Self::Edit => COMMANDS,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Contact => "Invite people",
            Self::Files => "Documents",
            Self::FruitRoving | Self::FruitVirtual => "Fruit",
            Self::Edit => "Edit",
        }
    }

    fn roving(self) -> bool {
        matches!(self, Self::Contact | Self::FruitRoving)
    }
}

struct Picker {
    example: Example,
    search: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
    current: usize,
    chosen: Vec<usize>,
    handles: Vec<FocusHandle>,
    list: FocusHandle,
    scroll: ScrollHandle,
}

impl Picker {
    fn activate(&mut self, index: usize) {
        self.current = index;
        if self.example == Example::Contact {
            if let Some(found) = self.chosen.iter().position(|item| *item == index) {
                self.chosen.remove(found);
            } else {
                self.chosen.push(index);
            }
        }
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.example;
        let roving = kind.roving();
        let rows = kind.rows();
        let colors = styles::colors();
        let list_focus = self.list.clone();
        let selection = self.chosen.as_slice();
        let mut host = styles::stack();
        if kind == Example::Files {
            host = host
                .child("Documents")
                .child(format!("{} items", rows.len()))
                .child("Name · Kind · Size");
        } else if kind == Example::Contact {
            host = host.child(format!("{} selected", selection.len()));
        }
        let list = div()
            .id("typeahead-list")
            .track_focus(&list_focus.tab_stop(!roving))
            .tab_stop(!roving)
            .role(gpui::Role::ListBox)
            .aria_label(kind.label())
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .max_h(px(180.))
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .on_key_down(
                cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if key == "escape" {
                        this.search.reset();
                        return;
                    }
                    let next = match key {
                        "up" => Some(this.current.saturating_sub(1)),
                        "down" => Some((this.current + 1).min(rows.len() - 1)),
                        "home" => Some(0),
                        "end" => Some(rows.len() - 1),
                        _ if is_typeahead_key(event) => {
                            let glyph = event.keystroke.key_char.as_deref().unwrap_or(key);
                            let character = if glyph == "space" {
                                Some(' ')
                            } else {
                                glyph.chars().next()
                            };
                            character.and_then(|character| {
                                let names =
                                    rows.iter().map(|(label, _)| *label).collect::<Vec<_>>();
                                this.search.search(
                                    &names,
                                    Some(this.current),
                                    character,
                                    (this.elapsed)(),
                                )
                            })
                        }
                        _ => return,
                    };
                    if let Some(next) = next {
                        this.current = next;
                        this.scroll.scroll_to_item(next);
                        if roving {
                            this.handles[next].focus(window, cx);
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            );
        let elements = rows.iter().enumerate().map(|(index, (name, detail))| {
            let view = cx.weak_entity();
            let handle = self.handles[index].clone();
            let current = index == self.current;
            let chosen = if kind == Example::Contact {
                selection.contains(&index)
            } else {
                current
            };
            div()
                .id(("typeahead-item", index))
                .role(gpui::Role::ListBoxOption)
                .aria_label(*name)
                .aria_selected(chosen)
                .when(roving, |row| {
                    row.track_focus(&handle.tab_stop(current)).tab_stop(current)
                })
                .when(!roving && current, |row| row.aria_active_descendant())
                .px_2()
                .py_1()
                .when(current, |row| row.bg(colors.surface_2))
                .child(*name)
                .children(
                    (!detail.is_empty())
                        .then(|| div().text_xs().text_color(colors.muted).child(*detail)),
                )
                .on_click(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.activate(index);
                        if roving {
                            this.handles[index].focus(window, cx);
                        } else {
                            this.list.focus(window, cx);
                        }
                        cx.notify();
                    });
                })
        });
        host.child(list.children(elements))
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let timeout = match example {
            Example::Contact | Example::Files => Some(Duration::from_millis(1000)),
            _ => None,
        };
        let executor = cx.background_executor().clone();
        let start = executor.now();
        Picker {
            example,
            search: create_typeahead(timeout),
            elapsed: Box::new(move || executor.now().duration_since(start)),
            current: 0,
            chosen: Vec::new(),
            handles: example.rows().iter().map(|_| cx.focus_handle()).collect(),
            list: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    })
}
