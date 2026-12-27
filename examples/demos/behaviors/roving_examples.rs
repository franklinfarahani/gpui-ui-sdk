use crate::shared::styles;
use gpui::{App, Context, Entity, Render, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    focus::{
        Orientation, RovingFocus, RovingFocusItem, RovingFocusKey, RovingFocusOptions,
        create_roving_focus,
    },
    input::Textarea,
    kernel::{Parts, commit},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Basic,
    Disabled,
    Ring,
    Remember,
}

const BASIC: &[&str] = &["Bold", "Italic", "Underline", "Strike"];
const DISABLED: &[&str] = &["Undo", "Redo", "Cut", "Copy", "Paste"];
const RING: &[&str] = &["Reply", "Forward", "Archive", "Snooze", "Delete", "Label"];
#[derive(Clone)]
struct Tool {
    index: usize,
    disabled: bool,
}

struct RovingDemo {
    example: Example,
    group: RovingFocus<Tool>,
    parts: Parts,
    bound: HashMap<SharedString, Subscription>,
}

impl RovingDemo {
    fn labels(&self) -> Vec<SharedString> {
        let names = match self.example {
            Example::Basic => BASIC,
            Example::Disabled => DISABLED,
            Example::Ring => RING,
            Example::Remember => &BASIC[..3],
        };
        names.iter().map(|name| SharedString::from(*name)).collect()
    }
}

impl Render for RovingDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.example;
        let list = self.labels();
        self.bound.retain(|label, _| list.contains(label));
        let palette = styles::colors();
        let mut tools = div()
            .id("roving-tools")
            .role(gpui::Role::Toolbar)
            .aria_label(match kind {
                Example::Disabled => "Edit",
                Example::Ring => "Message",
                Example::Remember => "Format",
                Example::Basic => "Formatting",
            })
            .flex()
            .gap_1()
            .when(kind == Example::Disabled, |d| {
                d.flex_col().aria_orientation(gpui::Orientation::Vertical)
            })
            .when(kind == Example::Ring, |d| {
                d.relative()
                    .size(px(240.))
                    .border_1()
                    .border_color(palette.line)
                    .rounded_full()
            })
            .when(!matches!(kind, Example::Disabled | Example::Ring), |d| {
                d.flex_wrap()
            });

        let rows = list
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let part = self.parts.ensure("item", name, cx);
                let disabled = kind == Example::Disabled && index < 2;
                let props = Rc::new(Tool { index, disabled });
                commit(&part, props.clone());
                self.bound
                    .entry(name.clone())
                    .or_insert_with(|| self.group.bind(part.clone(), window, cx));
                (name.clone(), part, props)
            })
            .collect::<Vec<_>>();
        self.group.check();

        for (name, part, props) in rows {
            let tab = self.group.tab_index(&RovingFocusItem {
                key: name.clone(),
                props: props.clone(),
                el: part.clone(),
            }) == 0;
            let stop = part.focus().clone();
            let keyboard = stop.clone();
            let offset = props.index as f32 / list.len().max(1) as f32 * std::f32::consts::TAU;
            let disabled = props.disabled;
            tools = tools.child(
                div()
                    .id(name.clone())
                    .track_focus(&stop.tab_stop(tab))
                    .tab_stop(tab)
                    .role(gpui::Role::Button)
                    .aria_label(name.clone())
                    .focus_visible(move |style| style.bg(palette.tint).border_color(palette.ink))
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(palette.line)
                    .when(kind == Example::Ring, |item| {
                        item.absolute()
                            .w(px(76.))
                            .h(px(32.))
                            .text_center()
                            .bg(palette.surface_1)
                            .left(px(81. + offset.sin() * 99.))
                            .top(px(103. - offset.cos() * 99.))
                    })
                    .when(disabled, |item| {
                        item.opacity(0.52)
                            .a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
                    })
                    .child(name)
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        if this
                            .group
                            .keydown(event, &keyboard, false, window, cx)
                            .is_some()
                        {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    })),
            );
        }

        styles::stack()
            .child(tools)
            .when(kind == Example::Remember, |host| {
                host.child(
                    div()
                        .capture_key_down(cx.listener(
                            |this, event: &gpui::KeyDownEvent, window, cx| {
                                let key = &event.keystroke;
                                if !key.modifiers.control && !key.modifiers.platform {
                                    return;
                                }
                                let label = match key.key.to_ascii_lowercase().as_str() {
                                    "b" => "Bold",
                                    "i" => "Italic",
                                    "u" => "Underline",
                                    _ => return,
                                };
                                this.group.remember(label.into());
                                window.prevent_default();
                                cx.stop_propagation();
                                cx.notify();
                            },
                        ))
                        .child(
                            Textarea::new()
                                .aria_label("Notes")
                                .default_value("Press Control or Command with U, then Shift+Tab.")
                                .h_16(),
                        ),
                )
            })
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| {
        let stop = Rc::new(RefCell::new(None::<SharedString>));
        let read = stop.clone();
        let mut options = RovingFocusOptions::<Tool>::new(
            "item",
            RovingFocusKey {
                get: Rc::new(move || read.borrow().clone()),
                set: Rc::new(move |key| {
                    stop.replace(key);
                }),
            },
        );
        let vertical = example == Example::Disabled;
        options.orientation = Some(Rc::new(move || {
            if vertical {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            }
        }));
        options.r#loop = Some(Rc::new(move || {
            matches!(example, Example::Ring | Example::Disabled)
        }));
        options.disabled = Some(Rc::new(|item| item.props.disabled));
        RovingDemo {
            example,
            group: create_roving_focus(options),
            parts: Parts::default(),
            bound: HashMap::new(),
        }
    })
}
