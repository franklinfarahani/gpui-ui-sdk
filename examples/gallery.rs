//! A gallery window that shows every demo, as the docs site does.

use gpui::{
    App, Context, Entity, FontWeight, KeyDownEvent, Role, Window, div, prelude::*, px, rgb,
};
use gpui_ui_sdk::{
    agent::{Access, Agent, Source, Step},
    calendar::{
        Calendar, CalendarDay, CalendarGrid, CalendarHeading, CalendarNext, CalendarPrevious,
        CalendarValue, CalendarWeek, CalendarWeekday, CalendarWeekdays,
    },
    collapsible::{Collapsible, CollapsiblePanel, CollapsibleTrigger},
    controls::CheckState,
    lists::ListItem,
    segmented_control::{
        SegmentedControl, SegmentedControlController, SegmentedControlItem,
        create_segmented_control_controller,
    },
    select::{
        Select, SelectBinding, SelectContent, SelectController, SelectItem, SelectTrigger,
        SelectValue,
    },
    slider::{
        SliderBinding, SliderControl, SliderIndicator, SliderOptions, SliderThumb, SliderTrack,
    },
    theme::Palette,
};

const HOSTS: [&str; 5] = [
    "Ada Lovelace",
    "Grace Hopper",
    "Alan Turing",
    "Margaret Hamilton",
    "Katherine Johnson",
];

const FORMATS: [&str; 3] = ["Remote", "In person", "Hybrid"];

struct MeetingFormat(SegmentedControlController);
impl MeetingFormat {
    fn selected(&self) -> Option<usize> {
        let value = self.0.get_value()?;
        FORMATS.iter().position(|item| *item == value.as_str())
    }
}
impl gpui_ui_sdk::agent::Control for MeetingFormat {
    fn name(&self) -> (&str, &str) {
        ("segmented-control", "Meeting format")
    }
    fn inspect(&self) -> gpui_ui_sdk::agent::State {
        gpui_ui_sdk::agent::State {
            value: self.selected().unwrap_or_default().into(),
            items: FORMATS.map(String::from).into(),
            actions: vec!["setValue"],
            ..Default::default()
        }
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let ("setValue", [value]) = (action, args) else {
            return Err("Expected one format".into());
        };
        let index = FORMATS
            .iter()
            .position(|item| Some(*item) == value.as_str())
            .or_else(|| usize::try_from(value.as_u64()?).ok())
            .ok_or("Unknown format")?;
        let key = *FORMATS.get(index).ok_or("Unknown format")?;
        if self.selected() != Some(index)
            && !self.0.set_value(Some(key.into()), Default::default(), cx)
        {
            return Err("Unavailable format".into());
        }
        cx.notify();
        Ok(())
    }
}

pub(crate) struct Gallery {
    agent: Entity<Agent>,
    assignee: SelectController,
    initial_focus: bool,
    host_binding: Entity<SelectBinding>,
    location: Entity<MeetingFormat>,
    duration: Entity<SliderBinding>,
    date: std::rc::Rc<std::cell::RefCell<Option<String>>>,
    reminders: bool,
    details: std::rc::Rc<std::cell::Cell<bool>>,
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
        let assignee = SelectController::new();
        let host_binding = cx.new(|cx| SelectBinding::new("Host", &assignee, window, cx));
        let location = cx.new(|_| MeetingFormat(create_segmented_control_controller()));
        let duration = cx.new(|cx| {
            SliderBinding::new(
                "Duration in minutes",
                SliderOptions {
                    min: 15.,
                    max: 120.,
                    step: 15.,
                    default_value: Some(45.0.into()),
                    ..Default::default()
                },
                |s| {
                    s.w_full().child(
                        SliderControl::new()
                            .w_full()
                            .h_7()
                            .flex()
                            .items_center()
                            .child(
                                SliderTrack::new()
                                    .relative()
                                    .w_full()
                                    .h_1()
                                    .rounded_full()
                                    .bg(rgb(0xced4dd))
                                    .child(SliderIndicator::new().rounded_full().bg(rgb(0x4169a5)))
                                    .child(
                                        SliderThumb::new()
                                            .aria_label("Duration in minutes")
                                            .size_4()
                                            .rounded_full()
                                            .bg(rgb(0x4169a5))
                                            .cursor_pointer(),
                                    ),
                            ),
                    )
                },
                cx,
            )
        });
        let date = std::rc::Rc::new(std::cell::RefCell::new(Some("2026-12-15".to_owned())));
        let agent = cx.new(|_| Agent::new(64));
        cx.observe(&agent, |_, _, cx| cx.notify()).detach();
        cx.observe(&host_binding, |_, _, cx| cx.notify()).detach();
        cx.observe(&duration, |_, _, cx| cx.notify()).detach();
        cx.observe(&location, |_, _, cx| cx.notify()).detach();

        Self {
            agent,
            assignee,
            initial_focus: true,
            host_binding,
            location,
            duration,
            date,
            reminders: true,
            details: Default::default(),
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
        let agent = self.agent.clone();
        cx.defer(move |cx| {
            agent.update(cx, |agent, cx| {
                agent.act(&steps, cx).expect("preset values are available");
            })
        });
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        if std::mem::take(&mut self.initial_focus) {
            let focus = self.assignee.clone();
            let agent = self.agent.clone();
            let host = self.host_binding.clone();
            let location = self.location.clone();
            let duration = self.duration.clone();
            window.defer(cx, move |window, cx| {
                focus.focus(window, cx);
                // Snapshot the controls only once their initial values are mounted.
                agent.update(cx, |agent, cx| {
                    agent.track(&host, Access::Interactive, cx);
                    agent.track(&location, Access::Interactive, cx);
                    agent.track(&duration, Access::Interactive, cx);
                });
            });
        }
        let selected = self.assignee.get_value();
        let host = selected.as_deref().unwrap_or(HOSTS[1]);
        let date = self
            .date
            .borrow()
            .as_deref()
            .map(|day| gpui_ui_sdk::date::format_date(day, Some("en-US"), None))
            .unwrap_or_else(|| "Choose a day".to_owned());
        let selection = self.date.clone();
        let calendar = Calendar::new()
            .default_month("2026-12")
            .today("2026-12-15")
            .default_value(CalendarValue::Single(Some("2026-12-15".into())))
            .on_value_change(move |value, _| {
                if let CalendarValue::Single(day) = value {
                    selection.replace(day);
                }
            })
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(CalendarPrevious::new().cursor_pointer().child("‹"))
                    .child(CalendarHeading::new().with_state(|h, s| h.child(s.label.clone())))
                    .child(CalendarNext::new().cursor_pointer().child("›")),
            )
            .child(CalendarWeekdays::new().flex().children((0..7).map(|i| {
                CalendarWeekday::new(i)
                    .w(px(34.))
                    .text_center()
                    .with_state(|d, s| d.child(s.label.clone()))
            })))
            .child(CalendarGrid::new(0).with_state(move |grid, s| {
                grid.flex().flex_col().children(s.weeks.iter().map(|week| {
                    CalendarWeek::new().flex().children(week.iter().map(|day| {
                        if day.hidden {
                            div().size(px(34.)).into_any_element()
                        } else {
                            CalendarDay::new(day.date.clone(), 0)
                                .size(px(34.))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .with_state(move |d, s| {
                                    d.when(s.selected, |d| {
                                        d.bg(rgb(palette.highlight))
                                            .text_color(rgb(palette.on_highlight))
                                    })
                                })
                                .child(day.date[8..].trim_start_matches('0').to_owned())
                                .into_any_element()
                        }
                    }))
                }))
            }));
        let location = FORMATS[self.location.read(cx).selected().unwrap_or_default()];
        let minutes = self.duration.read(cx).get_value().as_ref()[0];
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
                            let agent = this.agent.clone();
                            cx.defer(move |cx| {
                                agent.update(cx, |agent, cx| agent.undo_source(Source::Agent, cx));
                            });
                        })),
                )
            });

        let details = self.details.clone();
        let settings = div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .max_w(px(306.))
            .flex_none()
            .child(caption(palette, "Host"))
            .child(
                Select::new()
                    .controller(&self.assignee)
                    .default_value(HOSTS[1])
                    .items(HOSTS.map(|name| ListItem::new(name, name).disabled(name == HOSTS[2])))
                    .child(
                        SelectTrigger::new()
                            .aria_label("Host")
                            .flex()
                            .justify_between()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(palette.track))
                            .bg(rgb(palette.surface))
                            .child(SelectValue::new())
                            .child("▾"),
                    )
                    .child(
                        SelectContent::new()
                            .p_1()
                            .rounded_md()
                            .bg(rgb(palette.surface))
                            .border_1()
                            .border_color(rgb(palette.track))
                            .children(HOSTS.map(|name| {
                                SelectItem::new(name)
                                    .label(name)
                                    .disabled(name == HOSTS[2])
                                    .px_3()
                                    .py_2()
                                    .with_state(move |row, state| {
                                        row.when(state.highlighted, |row| {
                                            row.bg(rgb(palette.highlight))
                                        })
                                        .when(state.disabled, |row| row.opacity(0.5))
                                    })
                                    .child(name)
                            })),
                    ),
            )
            .child(caption(palette, "Meeting format"))
            .child(
                SegmentedControl::new()
                    .aria_label("Meeting format")
                    .controller(&self.location.read(cx).0)
                    .default_value(FORMATS[0])
                    .flex()
                    .gap_1()
                    .children(FORMATS.map(move |item| {
                        SegmentedControlItem::new(item)
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .with_state(move |d, state| {
                                d.when(state.checked, |d| d.bg(rgb(palette.highlight)))
                            })
                            .child(item)
                    })),
            )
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
            .child(
                Collapsible::new()
                    .on_open_change(move |open, _| details.set(open))
                    .child(
                        CollapsibleTrigger::new()
                            .id("details")
                            .cursor_pointer()
                            .child("More options"),
                    )
                    .child(CollapsiblePanel::new().child(palette.checkbox(
                        "agenda",
                        "Include agenda",
                        self.agenda,
                        cx.listener(|this, value: &CheckState, _, cx| {
                            this.agenda = *value;
                            cx.notify();
                        }),
                    ))),
            );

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
                                    .child(calendar),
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
            assert_eq!(gallery.assignee.get_value().as_deref(), Some(HOSTS[0]));
            assert_eq!(gallery.location.read(cx).selected(), Some(2));
            assert_eq!(gallery.duration.read(cx).get_value().as_ref()[0], 60.);
            gallery.duration.clone()
        });
        cx.focus(&duration);
        cx.simulate_keystrokes("right");
        let undo = cx.debug_bounds("undo-preset").unwrap().center();
        cx.simulate_click(undo, Default::default());
        view.read_with(cx, |gallery, cx| {
            assert_eq!(gallery.assignee.get_value().as_deref(), Some(HOSTS[1]));
            assert_eq!(gallery.location.read(cx).selected(), Some(0));
            assert_eq!(gallery.duration.read(cx).get_value().as_ref()[0], 75.);
        });
    }

    #[gpui::test]
    fn tab_dismisses_the_picker_and_moves_to_the_next_control(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(Gallery::new);
        cx.simulate_keystrokes("down down tab right");
        view.read_with(cx, |gallery, cx| {
            assert!(!gallery.assignee.is_open());
            assert_eq!(gallery.assignee.get_value().as_deref(), Some(HOSTS[1]));
            assert_eq!(gallery.location.read(cx).selected(), Some(1));
        });
        cx.simulate_keystrokes("tab right");
        view.read_with(cx, |gallery, cx| {
            assert_eq!(gallery.duration.read(cx).get_value().as_ref()[0], 60.);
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
        view.read_with(cx, |gallery, _| assert!(gallery.details.get()));
        cx.simulate_keystrokes("tab");
        press_space(cx);
        view.read_with(cx, |gallery, _| {
            assert_eq!(gallery.agenda, CheckState::Checked)
        });
    }
}
