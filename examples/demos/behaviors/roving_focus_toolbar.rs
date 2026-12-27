// Adapted from UI SDK's roving-focus-toolbar example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, FontWeight, IntoElement, Render, Role, Subscription, Toggled, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{Orientation, RovingFocus, create_roving_focus},
    input::Textarea,
    kernel::{Parts, commit},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Default, PartialEq)]
enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
enum Tool {
    Bold,
    Italic,
    Underline,
    Align(Align),
    Clear,
}

const TOOLS: [(Tool, &str); 7] = [
    (Tool::Bold, "Bold"),
    (Tool::Italic, "Italic"),
    (Tool::Underline, "Underline"),
    (Tool::Align(Align::Left), "Align Left"),
    (Tool::Align(Align::Center), "Align Center"),
    (Tool::Align(Align::Right), "Align Right"),
    (Tool::Clear, "Clear Formatting"),
];

impl Tool {
    fn icon(self) -> styles::Icon {
        match self {
            Self::Bold => styles::Icon("M6 4h8a4 4 0 0 1 0 8H6zm0 8h9a4 4 0 0 1 0 8H6z", 16.),
            Self::Italic => styles::Icon("M19 4h-9m4 16H5M15 4 9 20", 16.),
            Self::Underline => styles::Icon("M6 4v7a6 6 0 0 0 12 0V4M4 21h16", 16.),
            Self::Align(Align::Left) => styles::text_align_start_icon(),
            Self::Align(Align::Center) => styles::text_align_center_icon(),
            Self::Align(Align::Right) => styles::text_align_end_icon(),
            Self::Clear => styles::Icon("M3 4h13M7 4l-1 3m6-3L7 20m-3 0h7m5-8 5 6m0-6-5 6", 16.),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Format {
    bold: bool,
    italic: bool,
    underline: bool,
    align: Align,
}

impl Format {
    fn pressed(self, tool: Tool) -> Option<bool> {
        match tool {
            Tool::Bold => Some(self.bold),
            Tool::Italic => Some(self.italic),
            Tool::Underline => Some(self.underline),
            Tool::Align(align) => Some(self.align == align),
            Tool::Clear => None,
        }
    }

    fn disabled(self, tool: Tool) -> bool {
        matches!(tool, Tool::Clear) && self == Self::default()
    }

    fn apply(&mut self, tool: Tool) {
        match tool {
            Tool::Bold => self.bold = !self.bold,
            Tool::Italic => self.italic = !self.italic,
            Tool::Underline => self.underline = !self.underline,
            Tool::Align(align) => self.align = align,
            Tool::Clear => *self = Self::default(),
        }
    }
}

struct Memo {
    format: Rc<Cell<Format>>,
    group: RovingFocus<usize>,
    _bindings: Vec<Subscription>,
}

impl Render for Memo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let format = self.format.get();
        let items = self.group.items();
        let mut toolbar = div()
            .id("memo-toolbar")
            .role(Role::Toolbar)
            .aria_label("Formatting")
            .flex()
            .flex_wrap()
            .gap_1()
            .px_1()
            .py_1();
        for (label, range) in [("Text style", 0..3), ("Alignment", 3..6), ("Reset", 6..7)] {
            let mut group = div()
                .id(label)
                .role(Role::Group)
                .aria_label(label)
                .flex()
                .gap(px(2.))
                .px_1();
            if range.start != 0 {
                group = group.border_l_1().border_color(colors.line);
            }
            for item in items
                .iter()
                .filter(|item| range.contains(item.props.as_ref()))
            {
                let (tool, label) = TOOLS[*item.props];
                let disabled = format.disabled(tool);
                let pressed = format.pressed(tool);
                group = group.child(
                    spatial_examples::button(
                        &self.group,
                        item,
                        cx,
                        |_, _| {},
                        move |this, _, cx| {
                            let mut next = this.format.get();
                            if !next.disabled(tool) {
                                next.apply(tool);
                                this.format.set(next);
                                cx.notify();
                            }
                        },
                    )
                    .aria_label(label)
                    .when_some(pressed, |button, value| {
                        button.aria_toggled(Toggled::from(value))
                    })
                    .when(disabled, |button| {
                        button
                            .opacity(0.5)
                            .a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
                    })
                    .when(!disabled, |button| {
                        button.hover(move |style| style.bg(colors.tint))
                    })
                    .when(pressed == Some(true), |button| {
                        button.bg(colors.tint).border_1().border_color(colors.ink)
                    })
                    .focus_visible(move |style| style.border_1().border_color(colors.ink))
                    .size(px(30.))
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(colors.ink)
                    .child(tool.icon()),
                );
            }
            toolbar = toolbar.child(group);
        }

        div()
            .w_full()
            .h(px(320.))
            .flex()
            .flex_col()
            .rounded_lg()
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_1)
            .child(toolbar)
            .child(
                Textarea::new()
                    .id("memo-page")
                    .debug_selector(|| "Card message".into())
                    .aria_label("Card message")
                    .default_value(
                        "Happy birthday, Sam!\n\nHope the year ahead is full of good food, long walks and time for the things you love.\n\nSee you on Saturday.",
                    )
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_4()
                    .border_t_1()
                    .border_color(colors.line)
                    .text_color(colors.ink)
                    .line_height(px(22.))
                    .when(format.bold, |page| page.font_weight(FontWeight::SEMIBOLD))
                    .when(format.italic, |page| page.italic())
                    .when(format.underline, |page| page.underline())
                    .when(format.align == Align::Center, |page| page.text_center())
                    .when(format.align == Align::Right, |page| page.text_right()),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let format = Rc::new(Cell::new(Format::default()));
        let current = format.clone();
        let mut options = spatial_examples::options::<usize>("tool");
        options.orientation = Some(Rc::new(|| Orientation::Horizontal));
        options.disabled = Some(Rc::new(move |item| {
            current.get().disabled(TOOLS[*item.props].0)
        }));
        let group = create_roving_focus(options);
        let parts = Parts::default();
        let bindings = TOOLS
            .iter()
            .enumerate()
            .map(|(index, (_, label))| {
                let part = parts.ensure("tool", &(*label).into(), cx);
                commit(&part, Rc::new(index));
                group.bind(part, window, cx)
            })
            .collect();
        Memo {
            format,
            group,
            _bindings: bindings,
        }
    })
}
