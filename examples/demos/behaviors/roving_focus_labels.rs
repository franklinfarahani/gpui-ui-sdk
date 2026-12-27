// Adapted from UI SDK's roving-focus-labels example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, FontWeight, IntoElement, KeyDownEvent, Pixels, Render, Role,
    SharedString, Subscription, Toggled, Window, div, prelude::*, px, rgb,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, RovingFocusMoveContext, create_roving_focus},
    kernel::{Parts, commit},
};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

const LABELS: [(&str, u32); 10] = [
    ("Bug", 0xe5484d),
    ("Feature", 0x3e63dd),
    ("Design", 0xd6409f),
    ("Docs", 0x30a46c),
    ("Accessibility", 0x8e4ec6),
    ("Performance", 0xf76b15),
    ("Question", 0x0d9bd8),
    ("Help Wanted", 0x12a594),
    ("Good First Issue", 0xe2a336),
    ("Blocked", 0x8b8d98),
];

fn in_row(
    bounds: &[Bounds<Pixels>],
    context: &RovingFocusMoveContext<usize>,
    direction: f32,
) -> Option<SharedString> {
    let from = bounds.get(*context.from.props)?;
    context
        .items
        .iter()
        .filter_map(|item| {
            let bounds = bounds.get(*item.props)?;
            let row_gap = f32::from(bounds.top() - from.top()) * direction;
            let center_gap = f32::from(bounds.center().x - from.center().x).abs();
            (row_gap > 0.).then_some((&item.key, row_gap, center_gap))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.total_cmp(&b.2)))
        .map(|(key, _, _)| key.clone())
}

fn destination(
    bounds: &[Bounds<Pixels>],
    event: &KeyDownEvent,
    context: RovingFocusMoveContext<usize>,
) -> Option<SharedString> {
    let key = &event.keystroke;
    if key.modifiers.control || key.modifiers.platform {
        return None;
    }
    let step = if context.rtl { -1 } else { 1 };
    let offset = match key.key.as_str() {
        "down" => return in_row(bounds, &context, 1.).or(Some(context.from.key)),
        "up" => return in_row(bounds, &context, -1.).or(Some(context.from.key)),
        "home" => return context.items.first().map(|item| item.key.clone()),
        "end" => return context.items.last().map(|item| item.key.clone()),
        "left" => -step,
        "right" => step,
        _ => return None,
    };
    let index = context
        .items
        .iter()
        .position(|item| item.key == context.from.key)?;
    Some(
        index
            .checked_add_signed(offset)
            .and_then(|index| context.items.get(index))
            .map_or(context.from.key, |item| item.key.clone()),
    )
}

struct IssueLabels {
    group: RovingFocus<usize>,
    _bindings: Vec<Subscription>,
    applied: HashSet<usize>,
    bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
}

impl Render for IssueLabels {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let bounds = self.bounds.clone();
        let labels = div()
            .on_children_prepainted(move |children, _, _| {
                bounds.replace(children);
            })
            .id("issue-labels-list")
            .debug_selector(|| "issue-labels-list".into())
            .role(Role::Group)
            .aria_label("Labels")
            .flex()
            .flex_wrap()
            .gap_2()
            .mt_2()
            .children(self.group.items().into_iter().map(|item| {
                let index = *item.props;
                let (label, color) = LABELS[index];
                let color = rgb(color);
                let pressed = self.applied.contains(&index);
                spatial_examples::button(
                    &self.group,
                    &item,
                    cx,
                    |_, _| {},
                    move |this, _, cx| {
                        if !this.applied.remove(&index) {
                            this.applied.insert(index);
                        }
                        cx.notify();
                    },
                )
                .aria_label(label)
                .aria_toggled(Toggled::from(pressed))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(px(30.))
                .pl(px(10.))
                .pr(px(12.))
                .rounded_full()
                .border_1()
                .border_color(if pressed {
                    colors.ink.blend(color.opacity(0.7))
                } else {
                    colors.line
                })
                .bg(if pressed {
                    colors.surface_1.blend(color.opacity(0.16))
                } else {
                    colors.surface_1
                })
                .hover(move |style| style.bg(colors.tint))
                .focus_visible(styles::search_focus)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(
                    div()
                        .size(px(10.))
                        .flex_none()
                        .rounded_full()
                        .border_2()
                        .border_color(color)
                        .when(pressed, |dot| dot.bg(color)),
                )
                .child(label)
            }));
        div()
            .w_full()
            .flex()
            .flex_col()
            .p_4()
            .rounded_lg()
            .bg(colors.surface_1)
            .border_1()
            .border_color(colors.line)
            .child(
                div()
                    .id("issue-title")
                    .role(Role::Heading)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Checkout button overlaps the footer"),
            )
            .child(styles::hint().child("#128 opened two days ago by Maya"))
            .child(
                div()
                    .mt_4()
                    .pt_3()
                    .border_t_1()
                    .border_color(colors.line)
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Labels"),
            )
            .child(labels)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let mut options = spatial_examples::options("label");
        let bounds = Rc::new(RefCell::new(Vec::new()));
        let positions = bounds.clone();
        options.r#move = Some(Rc::new(move |event, context| {
            destination(&positions.borrow(), event, context)
        }));
        let group = create_roving_focus(options);
        let parts = Parts::default();
        let bindings = LABELS
            .into_iter()
            .enumerate()
            .map(|(index, (label, _))| {
                let part = parts.ensure("label", &label.into(), cx);
                commit(&part, Rc::new(index));
                group.bind(part, window, cx)
            })
            .collect();
        IssueLabels {
            bounds,
            group,
            _bindings: bindings,
            applied: HashSet::from([0, 2]),
        }
    })
}
