use gpui::{AnyElement, App, Context, Div, FocusHandle, Render, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    hover_card::{
        HoverCard, HoverCardArrow, HoverCardContent, HoverCardContentProps, HoverCardTrigger,
    },
    platform::{Align, Side},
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
            Example::Side => ("@ines", "Ines Ribeiro", "IR"),
            _ => ("@hollis", "Hollis Grant", "HG"),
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
                        cx.open_url(if person.2 == "IR" {
                            "https://example.com/people/ines"
                        } else {
                            "https://example.com/people/hollis"
                        });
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
                profile(person, rtl).relative().children(arrow.then(|| {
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
        let mut row = div().flex().gap(px(12.)).justify_center().child(trigger);
        if matches!(self.example, Example::Side) {
            row = row.child(
                div()
                    .id("change-side")
                    .role(Role::Button)
                    .tab_stop(true)
                    .child(format!("{:?}", self.side))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.side = match this.side {
                            Side::Bottom => Side::Right,
                            Side::Right => Side::Top,
                            Side::Top => Side::Left,
                            _ => Side::Bottom,
                        };
                        cx.notify();
                    })),
            );
        }
        if matches!(self.example, Example::Side) {
            row = row.child(
                div()
                    .id("change-alignment")
                    .role(Role::Button)
                    .tab_stop(true)
                    .child(format!("{:?}", self.align))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.align = match this.align {
                            Align::Start => Align::Center,
                            Align::Center => Align::End,
                            Align::End => Align::Start,
                        };
                        cx.notify();
                    })),
            );
        }
        div().child(row).children(content)
    }
}

fn profile(person: (&'static str, &'static str, &'static str), rtl: bool) -> Div {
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
        .child(div().rounded_full().p(px(8.)).child(person.2))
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
                .child("Design engineer on the payments team. Writes about forms and motion.")
                .child("Joined March 2021"),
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
        for (demo, label) in [("basic", "@hollis"), ("side", "@ines"), ("rtl", "@hollis")] {
            let clock = cx.executor();
            let cx = mount(&format!("hover-card/{demo}"), cx);
            assert!(nodes("Link", cx).iter().any(|node| node["label"] == label));
            assert!(cx.debug_bounds("profile-name").is_none());
            press("tab", cx);
            assert_eq!(focused(cx)["label"], label);
            clock.advance_clock(Duration::from_millis(600));
            cx.run_until_parked();
            assert!(cx.debug_bounds("profile-name").is_some());
            press("escape", cx);
            assert!(cx.debug_bounds("profile-name").is_none());
        }
    }
}
