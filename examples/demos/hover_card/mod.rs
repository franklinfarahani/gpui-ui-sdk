use gpui::{AnyElement, App, Context, Div, FocusHandle, Render, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    hover_card::{
        HoverCard, HoverCardArrow, HoverCardContent, HoverCardContentProps, HoverCardTrigger,
    },
    platform::{Align, Side},
    select::{Select, SelectContent, SelectItem, SelectLabel, SelectTrigger, SelectValue},
};

demos!(basic, side, rtl);

#[derive(Clone, Copy)]
enum Example {
    Basic,
    Side,
    Rtl,
}

struct Preview {
    card: std::rc::Rc<HoverCard>,
    trigger: FocusHandle,
    content: FocusHandle,
    example: Example,
    side: Side,
    align: Align,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        let person = match self.example {
            Example::Side => ("@ines", "Inès Moreau", ""),
            Example::Rtl => ("هوليس غرانت", "هوليس غرانت", ""),
            Example::Basic => ("@hollis", "Hollis Grant", "HG"),
        };
        let url = if matches!(self.example, Example::Side) {
            "https://example.com/people/ines"
        } else {
            "https://example.com/people/hollis"
        };
        let trigger = HoverCardTrigger::bind(
            Some(&self.card),
            "profile-trigger".into(),
            self.trigger.clone(),
            None,
            Default::default(),
            window,
            cx,
            |_| {
                div()
                    .id("profile-link")
                    .role(Role::Link)
                    .aria_label(person.0)
                    .text_color(colors.ink)
                    .underline()
                    .child(person.0)
                    .on_click(move |_, _, cx| {
                        cx.open_url(url);
                    })
            },
        );
        let rtl = matches!(self.example, Example::Rtl);
        let arrow = !matches!(self.example, Example::Basic);
        let card = self.card.clone();
        let side = self.side;
        let content = HoverCardContent::bind(
            &self.card,
            self.content.clone(),
            HoverCardContentProps {
                side: Some(self.side),
                align: Some(if rtl { Align::End } else { self.align }),
                side_offset: (!matches!(self.example, Example::Basic)).then_some(px(10.)),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                profile(person, rtl, arrow)
                    .relative()
                    .children(arrow.then(|| {
                        HoverCardArrow::bind(&card, |state| {
                            div()
                                .absolute()
                                .size(px(8.))
                                .bg(colors.paper)
                                .when(state.open, |arrow| match side {
                                    Side::Top => arrow.bottom(px(-4.)).left(px(20.)),
                                    Side::Left => arrow.right(px(-4.)).top(px(20.)),
                                    Side::Right => arrow.left(px(-4.)).top(px(20.)),
                                    _ => arrow.top(px(-4.)).left(px(20.)),
                                })
                                .into_any_element()
                        })
                    }))
            },
        );
        let row = div().flex().gap(px(12.)).justify_center().child(trigger);
        let controls = matches!(self.example, Example::Side).then(|| {
            let side = cx.weak_entity();
            let align = side.clone();
            div()
                .flex()
                .gap_3()
                .child(choice(
                    "Side",
                    &["Top", "Right", "Bottom", "Left"],
                    match self.side {
                        Side::Top => "Top",
                        Side::Right => "Right",
                        Side::Left => "Left",
                        _ => "Bottom",
                    },
                    move |value, cx| {
                        _ = side.update(cx, |this, cx| {
                            this.side = match value {
                                "Top" => Side::Top,
                                "Right" => Side::Right,
                                "Left" => Side::Left,
                                _ => Side::Bottom,
                            };
                            cx.notify();
                        });
                    },
                ))
                .child(choice(
                    "Align",
                    &["Start", "Center", "End"],
                    match self.align {
                        Align::Start => "Start",
                        Align::Center => "Center",
                        Align::End => "End",
                    },
                    move |value, cx| {
                        _ = align.update(cx, |this, cx| {
                            this.align = match value {
                                "Start" => Align::Start,
                                "End" => Align::End,
                                _ => Align::Center,
                            };
                            cx.notify();
                        });
                    },
                ))
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(controls)
            .child(row)
            .children(content)
    }
}

fn choice(
    label: &'static str,
    names: &'static [&'static str],
    picked: &'static str,
    set: impl Fn(&str, &mut App) + 'static,
) -> Select {
    let colors = crate::shared::styles::colors();
    Select::new()
        .id(label)
        .value(Some(gpui::SharedString::from(picked)))
        .on_value_change(move |value, _, _, cx| {
            if let Some(value) = value.as_deref() {
                set(value, cx);
            }
        })
        .child(SelectLabel::new().child(label))
        .child(
            SelectTrigger::new()
                .px_2()
                .py_1()
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .child(SelectValue::new())
                .child(" ⌄"),
        )
        .child(
            SelectContent::new()
                .bg(colors.paper)
                .rounded_md()
                .shadow_lg()
                .p_1()
                .children(
                    names
                        .iter()
                        .map(|name| SelectItem::new(*name).px_2().py_1().child(*name)),
                ),
        )
}

fn profile(person: (&'static str, &'static str, &'static str), rtl: bool, compact: bool) -> Div {
    let colors = crate::shared::styles::colors();
    div()
        .flex()
        .items_start()
        .when(rtl, |row| row.flex_row_reverse())
        .gap(px(12.))
        .w(px(260.))
        .p(px(12.))
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .bg(colors.paper)
        .children((!compact).then(|| div().rounded_full().p(px(8.)).child(person.2)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .id("profile-name")
                        .debug_selector(|| "profile-name".into())
                        .child(person.1),
                )
                .child(if rtl {
                    "مهندس تصميم في فريق المدفوعات."
                } else if compact {
                    "Product designer. Leads the checkout redesign."
                } else {
                    "Design engineer on the payments team. Writes about forms and motion."
                })
                .children((!compact).then_some("Joined March 2021")),
        )
}

fn render_example(example: Example, window: &mut Window, cx: &mut App) -> AnyElement {
    let view = window.use_keyed_state("hover-card-example", cx, |window, cx| Preview {
        card: std::rc::Rc::new(HoverCard::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        example,
        side: Side::Bottom,
        align: Align::Center,
    });
    view.into_any_element()
}

#[cfg(test)]
mod tests {
    use crate::tests::{focused, mount, nodes, press};
    use gpui::TestAppContext;
    use std::time::Duration;

    #[gpui::test]
    fn hover_card_demos_preview_the_profile_from_keyboard_focus(cx: &mut TestAppContext) {
        for (demo, label) in [
            ("basic", "@hollis"),
            ("side", "@ines"),
            ("rtl", "هوليس غرانت"),
        ] {
            let clock = cx.executor();
            let cx = mount(&format!("hover-card/{demo}"), cx);
            assert!(nodes("Link", cx).iter().any(|node| node["label"] == label));
            assert!(cx.debug_bounds("profile-name").is_none());
            press(if demo == "side" { "tab tab tab" } else { "tab" }, cx);
            assert_eq!(focused(cx)["label"], label);
            clock.advance_clock(Duration::from_millis(600));
            cx.run_until_parked();
            assert!(cx.debug_bounds("profile-name").is_some());
            press("escape", cx);
            assert!(cx.debug_bounds("profile-name").is_none());
        }
    }
}
