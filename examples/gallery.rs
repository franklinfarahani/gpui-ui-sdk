//! A gallery window that shows every demo, as the docs site does.

use gpui::{
    App, Context, Entity, Focusable, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, px,
    rgb,
};
use gpui_ui_sdk::{
    Calendar, ChoiceGroup, ChoiceStyle, Select, Slider,
    agent::{Access, Agent, Source, Step},
    calendar::{DateBounds, Selection},
    controls::{CheckState, Disclosure},
    navigation::Item,
    number::StepRange,
    theme::Palette,
    time::{Date, Month},
};

pub(crate) struct Gallery {
    agent: Entity<Agent>,
    assignee: Entity<Select>,
    location: Entity<ChoiceGroup>,
    duration: Entity<Slider>,
    date: Entity<Calendar>,
    reminders: bool,
    details: Disclosure,
    agenda: CheckState,
}

#[cfg(not(target_family = "wasm"))]
fn install_palette(window: &Window, cx: &mut App) {
    cx.set_global(Palette::for_appearance(window.appearance()));
    window
        .observe_window_appearance(|window, cx| {
            cx.set_global(Palette::for_appearance(window.appearance()));
            cx.refresh_windows();
        })
        .detach();
}

impl Gallery {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let assignee = cx.new(|cx| {
            let mut items = [
                "Ada Lovelace",
                "Grace Hopper",
                "Alan Turing",
                "Margaret Hamilton",
                "Katherine Johnson",
            ]
            .map(Item::new);
            items[2].disabled = true;
            Select::new("Host", items.into(), Some(1), window, cx)
        });
        let location = cx.new(|cx| {
            ChoiceGroup::new(
                "Meeting format",
                ["Remote", "In person", "Hybrid"].map(Item::new).into(),
                ChoiceStyle::Segmented,
                0,
                cx,
            )
        });
        let duration = cx.new(|cx| {
            Slider::new(
                "Duration in minutes",
                StepRange {
                    min: 15.,
                    max: 120.,
                    step: 15.,
                },
                45.,
                cx,
            )
        });
        let day = Date::from_calendar_date(2026, Month::December, 15).unwrap();
        let date = cx
            .new(|cx| Calendar::new(day, Selection::Single(Some(day)), DateBounds::default(), cx));
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(64);
            agent.track(&assignee, Access::Interactive, cx);
            agent.track(&location, Access::Interactive, cx);
            agent.track(&duration, Access::Interactive, cx);
            agent
        });
        cx.observe(&agent, |_, _, cx| cx.notify()).detach();
        cx.observe(&assignee, |_, _, cx| cx.notify()).detach();
        cx.observe(&duration, |_, _, cx| cx.notify()).detach();
        cx.observe(&date, |_, _, cx| cx.notify()).detach();
        cx.observe(&location, |_, _, cx| cx.notify()).detach();
        window.focus(&assignee.focus_handle(cx), cx);
        Self {
            agent,
            assignee,
            location,
            duration,
            date,
            reminders: true,
            details: Disclosure::default(),
            agenda: CheckState::Unchecked,
        }
    }

    fn apply_preset(&self, cx: &mut App) {
        let steps = [
            ("Host", serde_json::json!("Ada Lovelace")),
            ("Meeting format", serde_json::json!("Hybrid")),
            ("Duration in minutes", serde_json::json!(60)),
        ]
        .map(|(target, value)| Step {
            target: target.into(),
            action: "setValue".into(),
            args: vec![value],
        });
        self.agent.update(cx, |agent, cx| {
            agent.act(&steps, cx).expect("preset values are available");
        });
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let host = self
            .assignee
            .read(cx)
            .value()
            .map_or("Unassigned", |v| v.label.as_str());
        let date = match self.date.read(cx).selection() {
            Selection::Single(Some(d)) => format!("{} {}, {}", d.month(), d.day(), d.year()),
            _ => "Choose a day".to_string(),
        };
        let location =
            ["Remote", "In person", "Hybrid"][self.location.read(cx).selected().unwrap()];
        let minutes = self.duration.read(cx).value();
        let summary = format!("{date}   ·   {minutes} min   ·   {location}   ·   {host}");

        #[cfg(target_family = "wasm")]
        window.set_window_title(&summary);

        let (history, cursor) = self.agent.read(cx).history();
        let can_undo = history[..cursor]
            .iter()
            .any(|change| change.source == Source::Agent && !change.reverted);
        let preset = div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .id("apply-preset")
                    .debug_selector(|| "apply-preset".into())
                    .role(Role::Button)
                    .aria_label("Apply team review preset")
                    .focusable()
                    .tab_stop(true)
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(palette.accent))
                    .text_color(rgb(palette.on_accent))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(palette.accent_hover)))
                    .focus(|s| s.bg(rgb(palette.accent_focus)))
                    .child("Apply team review preset")
                    .on_click(cx.listener(|this, _, _, cx| this.apply_preset(cx))),
            )
            .when(can_undo, |row| {
                row.child(
                    div()
                        .id("undo-preset")
                        .debug_selector(|| "undo-preset".into())
                        .role(Role::Button)
                        .aria_label("Undo preset")
                        .focusable()
                        .tab_stop(true)
                        .cursor_pointer()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .text_color(rgb(palette.on_highlight))
                        .hover(|s| s.bg(rgb(palette.highlight)))
                        .focus(|s| s.bg(rgb(palette.track)))
                        .child("Undo preset")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.agent
                                .update(cx, |agent, cx| agent.undo_source(Source::Agent, cx));
                        })),
                )
            });

        let settings = div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .max_w(px(306.))
            .flex_none()
            .child(caption(palette, "Host"))
            .child(self.assignee.clone())
            .child(caption(palette, "Meeting format"))
            .child(self.location.clone())
            .child(self.duration.clone())
            .child(palette.switch(
                "reminder",
                "Send reminder",
                self.reminders,
                cx.listener(|this, value: &bool, _, cx| {
                    this.reminders = *value;
                    cx.notify();
                }),
            ))
            .child(palette.disclosure(
                "details",
                "More options",
                self.details.open,
                cx.listener(|this, _, _, cx| {
                    this.details.toggle();
                    cx.notify();
                }),
            ))
            .when(self.details.open, |d| {
                d.child(palette.checkbox(
                    "agenda",
                    "Include agenda",
                    self.agenda,
                    cx.listener(|this, value: &CheckState, _, cx| {
                        this.agenda = *value;
                        cx.notify();
                    }),
                ))
            });

        div()
            .id("gallery")
            .when(cfg!(target_family = "wasm"), |d| d.font_family("Geist"))
            .size_full()
            .overflow_scroll()
            .bg(rgb(palette.background))
            .text_color(rgb(palette.text))
            .text_sm()
            .when_else(
                window.viewport_size().width < px(740.),
                |d| d.p_2(),
                |d| d.p_6(),
            )
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                let m = stroke.modifiers;
                if stroke.key == "tab" && !m.alt && !m.control && !m.platform {
                    if m.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .mx_auto()
                    .max_w(px(720.))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Schedule a meeting"),
                    )
                    .child(
                        div()
                            .bg(rgb(palette.surface))
                            .border_1()
                            .border_color(rgb(palette.track))
                            .rounded_xl()
                            .when_else(
                                window.viewport_size().width < px(740.),
                                |d| d.p_2(),
                                |d| d.p_5(),
                            )
                            .flex()
                            .flex_wrap()
                            .gap_6()
                            .justify_between()
                            .child(settings)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(caption(palette, "Date"))
                                    .child(self.date.clone()),
                            ),
                    )
                    .child(
                        div()
                            .rounded_lg()
                            .p_4()
                            .bg(rgb(palette.highlight))
                            .text_color(rgb(palette.on_highlight))
                            .child(summary),
                    )
                    .child(preset),
            )
    }
}

fn caption(palette: Palette, label: &'static str) -> gpui::Div {
    div().text_sm().text_color(rgb(palette.muted)).child(label)
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    use gpui::{Bounds, QuitMode, WindowBounds, WindowOptions, size};
    let smoke = std::env::args().any(|arg| arg == "--smoke-test");
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(790.), px(656.)), cx);
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |window, cx| {
                    install_palette(window, cx);
                    window.set_window_title("UI SDK for GPUI");
                    if smoke {
                        window.on_next_frame(|window, _| {
                            window.on_next_frame(|window, _| {
                                println!("Gallery reached its second frame");
                                window.remove_window();
                            });
                        });
                    }
                    cx.new(|cx| Gallery::new(window, cx))
                },
            );
            cx.spawn(async move |cx| {
                opening.await.expect("open the gallery window");
                cx.update(|cx| cx.activate(true));
            })
            .detach();
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn undo_preset_keeps_a_later_duration_edit(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Gallery::new);
        let apply = cx.debug_bounds("apply-preset").unwrap().center();
        cx.simulate_click(apply, Default::default());
        let duration = view.read_with(cx, |gallery, cx| {
            assert_eq!(gallery.assignee.read(cx).selected(), Some(0));
            assert_eq!(gallery.location.read(cx).selected(), Some(2));
            assert_eq!(gallery.duration.read(cx).value(), 60.);
            gallery.duration.clone()
        });
        cx.focus(&duration);
        cx.simulate_keystrokes("right");
        let undo = cx.debug_bounds("undo-preset").unwrap().center();
        cx.simulate_click(undo, Default::default());
        view.read_with(cx, |gallery, cx| {
            assert_eq!(gallery.assignee.read(cx).selected(), Some(1));
            assert_eq!(gallery.location.read(cx).selected(), Some(0));
            assert_eq!(gallery.duration.read(cx).value(), 75.);
        });
    }

    #[gpui::test]
    fn tab_dismisses_the_picker_and_moves_to_the_next_control(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Gallery::new);
        cx.simulate_keystrokes("down down tab right");
        view.read_with(cx, |gallery, cx| {
            assert_eq!(gallery.assignee.read(cx).highlighted(), None);
            assert_eq!(gallery.assignee.read(cx).selected(), Some(1));
            assert_eq!(gallery.location.read(cx).selected(), Some(1));
        });
        cx.simulate_keystrokes("tab right");
        view.read_with(cx, |gallery, cx| {
            assert_eq!(gallery.duration.read(cx).value(), 60.);
        });
    }

    fn press_space(cx: &mut gpui::VisualTestContext) {
        cx.simulate_keystrokes("space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke {
                key: "space".into(),
                ..Default::default()
            },
        });
    }

    #[gpui::test]
    fn tab_and_space_operate_controlled_widgets(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Gallery::new);
        cx.simulate_keystrokes("tab tab tab");
        press_space(cx);
        view.read_with(cx, |gallery, _| assert!(!gallery.reminders));
        cx.simulate_keystrokes("tab");
        press_space(cx);
        view.read_with(cx, |gallery, _| assert!(gallery.details.open));
        cx.simulate_keystrokes("tab");
        press_space(cx);
        view.read_with(cx, |gallery, _| {
            assert_eq!(gallery.agenda, CheckState::Checked)
        });
    }
}
