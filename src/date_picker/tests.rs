use super::*;
use gpui::{
    Context, FocusHandle, Modifiers, Render, TestAppContext, VisualTestContext, div, prelude::*, px,
};

struct Page {
    picker: Rc<DatePicker>,
    options: DatePickerOptions,
    trigger: FocusHandle,
    content: FocusHandle,
}

impl Page {
    fn new(options: DatePickerOptions, w: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            picker: Rc::new(DatePicker::new(options.clone(), w, cx)),
            options,
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
        }
    }
}

impl Render for Page {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.picker.configure(self.options.clone(), w, cx);
        let start = DatePickerInput::bind(
            &self.picker,
            "start-date",
            Default::default(),
            w,
            cx,
            |input, _| input.aria_label("Due date").w(px(120.)),
        );
        let end = (self.options.mode == DatePickerMode::Range).then(|| {
            DatePickerInput::bind(
                &self.picker,
                "end-date",
                DatePickerInputProps { end: true },
                w,
                cx,
                |input, _| input.w(px(120.)),
            )
        });
        let trigger = DatePickerTrigger::bind(
            &self.picker,
            "date-trigger".into(),
            self.trigger.clone(),
            w,
            cx,
            |_| {
                div()
                    .id("date-trigger")
                    .debug_selector(|| "date-picker-trigger".into())
                    .w(px(80.))
                    .h(px(24.))
                    .child("Calendar")
            },
        );
        let picker = self.picker.clone();
        let content =
            DatePickerContent::bind(
                &self.picker,
                self.content.clone(),
                Default::default(),
                w,
                cx,
                move |_, calendar| {
                    let preset = DatePickerPreset::bind(
                        &picker,
                        DatePickerPresetProps {
                            value: if picker.state().mode == DatePickerMode::Range {
                                range("2026-10-09", "2026-10-16")
                            } else {
                                single("2026-10-24")
                            },
                        },
                        |_| {
                            div()
                                .id("preset-date")
                                .aria_label("Preset")
                                .w(px(80.))
                                .h(px(24.))
                                .debug_selector(|| "preset-date".into())
                        },
                    );
                    div()
                        .child(
                            calendar
                                .child(DatePickerHeading::new().with_state(|heading, state| {
                                    heading.child(state.label.clone())
                                }))
                                .child(DatePickerGrid::new(0).with_state(|grid, state| {
                                    grid.children(state.weeks.iter().map(|row| {
                                        DatePickerWeek::new().flex().children(
                                            row.iter().filter(|cell| !cell.hidden).map(|cell| {
                                                let date = cell.date.clone();
                                                let id = date.clone();
                                                DatePickerDay::new(date, 0)
                                                    .w(px(30.))
                                                    .h(px(25.))
                                                    .render(move |props, state, _, _| {
                                                        props
                                                            .apply(
                                                                div()
                                                                    .w(px(30.))
                                                                    .h(px(25.))
                                                                    .child(state.label.clone()),
                                                            )
                                                            .debug_selector(move || {
                                                                format!("picker-day-{id}")
                                                            })
                                                    })
                                            }),
                                        )
                                    }))
                                })),
                        )
                        .child(preset)
                },
            );
        let clear = DatePickerClear::bind(&self.picker, |_| {
            div()
                .id("clear-date")
                .absolute()
                .left(px(300.))
                .top(px(10.))
                .w(px(80.))
                .h(px(24.))
                .debug_selector(|| "clear-date".into())
        });
        self.picker.bind(
            "date-picker-root",
            div()
                .size_full()
                .child(start)
                .children(end)
                .child(trigger)
                .child(clear)
                .children(content),
        )
    }
}

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.run_until_parked();
}

#[gpui::test]
#[cfg(debug_assertions)]
fn picker_trigger_toggles_and_calendar_selection_honors_close_on_select(cx: &mut TestAppContext) {
    let api = create_date_picker_controller();
    let (_, cx) = cx.add_window_view(|w, cx| {
        Page::new(
            DatePickerOptions {
                controller: Some(api.clone()),
                default_month: Some("2026-10".into()),
                today: Some("2026-10-16".into()),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    redraw(cx);
    let trigger = cx.debug_bounds("date-picker-trigger").unwrap();
    cx.simulate_click(trigger.center(), Modifiers::default());
    redraw(cx);
    assert!(api.is_open());
    assert_eq!(api.get_month().as_deref(), Some("2026-10"));
    let day = cx.debug_bounds("picker-day-2026-10-17").unwrap();
    cx.simulate_click(day.center(), Modifiers::default());
    redraw(cx);
    assert_eq!(
        api.get_value(),
        DatePickerValue::Single("2026-10-17".into())
    );
    assert!(!api.is_open());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn date_picker_popup_preset_leaves_opening_to_the_component(cx: &mut TestAppContext) {
    struct RawPopup(crate::popups::PopupController, FocusHandle);

    impl Render for RawPopup {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            crate::popups::popup_trigger(
                &self.0,
                "raw-datepicker-trigger".into(),
                self.1.clone(),
                None,
                Default::default(),
                window,
                cx,
                |_| {
                    div()
                        .debug_selector(|| "raw-picker-trigger".into())
                        .size(px(32.))
                },
            )
        }
    }

    let popup = create_popup(DATE_PICKER_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, cx| RawPopup(popup.clone(), cx.focus_handle()));
    redraw(cx);
    let trigger = cx.debug_bounds("raw-picker-trigger").unwrap().center();
    cx.simulate_click(trigger, Modifiers::default());
    redraw(cx);
    assert!(!popup.is_open());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn selecting_the_held_date_closes_without_a_second_value_proposal(cx: &mut TestAppContext) {
    let api = create_date_picker_controller();
    let proposals = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let proposals = proposals.clone();
        Page::new(
            DatePickerOptions {
                controller: Some(api.clone()),
                default_value: Some(single("2026-10-17")),
                default_month: Some("2026-10".into()),
                on_value_change: Some(Rc::new(move |_, _| proposals.set(proposals.get() + 1))),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    redraw(cx);
    let trigger = cx.debug_bounds("date-picker-trigger").unwrap().center();
    cx.simulate_click(trigger, Modifiers::default());
    redraw(cx);
    assert!(api.is_open());

    let held_day = cx.debug_bounds("picker-day-2026-10-17").unwrap().center();
    cx.simulate_click(held_day, Modifiers::default());
    redraw(cx);
    assert!(!api.is_open());
    assert_eq!(api.get_value(), single("2026-10-17"));
    assert_eq!(proposals.get(), 0);
}

#[gpui::test]
fn picker_calendar_operations_keep_input_and_preset_month_reasons(cx: &mut TestAppContext) {
    let api = create_date_picker_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let changes = changes.clone();
        Page::new(
            DatePickerOptions {
                controller: Some(api.clone()),
                default_month: Some("2026-10".into()),
                on_month_change: Some(Rc::new(move |month, details| {
                    changes.borrow_mut().push((month, details.reason));
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.update(|window, cx| {
        assert!(api.previous(
            ChangeOptions {
                reason: Some(DatePickerMonthChangeReason::InputCommit),
                event: None
            },
            window,
            cx,
        ));
        assert!(api.next(
            ChangeOptions {
                reason: Some(DatePickerMonthChangeReason::PresetPress),
                event: None
            },
            window,
            cx,
        ));
    });
    assert_eq!(
        *changes.borrow(),
        [
            ("2026-09".into(), DatePickerMonthChangeReason::InputCommit),
            ("2026-10".into(), DatePickerMonthChangeReason::PresetPress),
        ]
    );
}

#[gpui::test]
fn controlled_picker_follows_owner_value(cx: &mut TestAppContext) {
    let api = create_date_picker_controller();
    let (view, cx) = cx.add_window_view(|w, cx| {
        Page::new(
            DatePickerOptions {
                controller: Some(api.clone()),
                value: Some(DatePickerValue::None),
                open: Some(false),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    let proposed = DatePickerValue::Single("2026-10-16".into());
    cx.update(|w, cx| {
        assert!(api.set_open(true, Default::default(), w, cx));
        assert!(api.set_value(proposed.clone(), Default::default(), w, cx));
        assert_eq!(api.get_value(), DatePickerValue::None);
        assert!(!api.is_open());
    });
    view.update(cx, |page, cx| {
        page.options.value = Some(proposed.clone());
        page.options.open = Some(true);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(api.get_value(), proposed);
    assert_eq!(api.get_month().as_deref(), Some("2026-10"));
    assert!(api.is_open());
}

#[gpui::test]
fn range_waits_for_both_fields_and_keeps_invalid_text(cx: &mut TestAppContext) {
    let api = create_date_picker_controller();
    let (_, cx) = cx.add_window_view(|w, cx| {
        Page::new(
            DatePickerOptions {
                controller: Some(api.clone()),
                mode: DatePickerMode::Range,
                locale: Some("de-DE".into()),
                today: Some("2026-06-03".into()),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    cx.update(|w, cx| {
        api.input(false, "16.10.2026".into(), w);
        api.commit_input(false, None, w, cx);
        assert_eq!(api.get_value(), DatePickerValue::None);
        assert_eq!(api.get_month().as_deref(), Some("2026-10"));
        api.input(true, "oops".into(), w);
        api.commit_input(true, None, w, cx);
        assert_eq!(api.display(true), "oops");
        assert_eq!(api.get_value(), DatePickerValue::None);
        api.input(true, "18.10.2026".into(), w);
        api.commit_input(true, None, w, cx);
        assert_eq!(
            api.get_value(),
            DatePickerValue::Range(["2026-10-16".into(), "2026-10-18".into()])
        );
    });
}

#[gpui::test]
fn date_picker_submits_iso_value_once_under_field_name(cx: &mut TestAppContext) {
    use crate::{
        field::Field,
        form::{Form, FormController, FormData},
    };

    struct Host {
        page: gpui::Entity<Page>,
        form: FormController,
        submitted: Rc<RefCell<FormData>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let submitted = self.submitted.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted.replace(data.clone());
                })
                .child(Field::new().name("arrival").child(self.page.clone()))
        }
    }

    let form = FormController::new();
    let submitted = Rc::new(RefCell::new(FormData::default()));
    let (_, cx) = cx.add_window_view(|w, cx| Host {
        page: cx.new(|cx| {
            Page::new(
                DatePickerOptions {
                    default_value: Some(DatePickerValue::Single("2026-10-16".into())),
                    locale: Some("de-DE".into()),
                    ..Default::default()
                },
                w,
                cx,
            )
        }),
        form: form.clone(),
        submitted: submitted.clone(),
    });
    redraw(cx);
    cx.update(|w, cx| form.submit(w, cx));
    let entries = submitted.borrow();
    assert_eq!(
        entries
            .get_all("arrival")
            .iter()
            .map(|date| date.as_text().unwrap().as_str())
            .collect::<Vec<_>>(),
        ["2026-10-16"]
    );
    assert_eq!(entries.iter().count(), 1);
}

#[gpui::test]
fn date_picker_form_refuses_reversed_drafts_then_commits_each_valid_endpoint_once(
    cx: &mut TestAppContext,
) {
    use crate::form::{Form, FormController, FormData};

    struct Host {
        picker: gpui::Entity<Page>,
        form: FormController,
        submissions: Rc<RefCell<Vec<FormData>>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let submissions = self.submissions.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| submissions.borrow_mut().push(data.clone()))
                .child(self.picker.clone())
        }
    }

    let form = FormController::new();
    let picker = create_date_picker_controller();
    let submissions = Rc::new(RefCell::new(Vec::new()));
    let initial = range("2026-10-10", "2026-10-20");
    let (_, cx) = cx.add_window_view(|window, cx| Host {
        picker: cx.new(|cx| {
            Page::new(
                DatePickerOptions {
                    controller: Some(picker.clone()),
                    mode: DatePickerMode::Range,
                    default_value: Some(initial.clone()),
                    start_name: Some("arrival".into()),
                    end_name: Some("departure".into()),
                    required: true,
                    ..Default::default()
                },
                window,
                cx,
            )
        }),
        form: form.clone(),
        submissions: submissions.clone(),
    });
    redraw(cx);
    cx.update(|window, cx| {
        picker.input(false, "2026-10-24".into(), window);
        form.submit(window, cx);
        assert!(submissions.borrow().is_empty());
        assert_eq!(picker.get_value(), initial);
        assert_eq!(picker.display(false), "2026-10-24");

        picker.input(false, "2026-10-11".into(), window);
        form.submit(window, cx);
        assert_eq!(picker.get_value(), range("2026-10-11", "2026-10-20"));

        form.reset(window, cx);
        assert_eq!(picker.get_value(), initial);
        form.submit(window, cx);
    });
    let submitted = submissions.borrow();
    assert_eq!(submitted.len(), 2);
    for (date, data) in ["2026-10-11", "2026-10-10"]
        .into_iter()
        .zip(submitted.iter())
    {
        let entries: Vec<_> = data
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_text().unwrap().as_str()))
            .collect();
        assert_eq!(entries, [("arrival", date), ("departure", "2026-10-20")]);
    }
}

fn single(date: &str) -> DatePickerValue {
    DatePickerValue::Single(date.into())
}
fn range(start: &str, end: &str) -> DatePickerValue {
    DatePickerValue::Range([start.into(), end.into()])
}

fn mount_picker(
    cx: &mut TestAppContext,
    mut options: DatePickerOptions,
) -> (DatePickerApi, gpui::Entity<Page>, &mut VisualTestContext) {
    let api = create_date_picker_controller();
    options.controller = Some(api.clone());
    let (page, cx) = cx.add_window_view(|w, cx| Page::new(options, w, cx));
    redraw(cx);
    (api, page, cx)
}

fn type_date(api: &DatePickerApi, end: bool, text: &str, w: &mut Window, cx: &mut App) {
    api.input(end, text.into(), w);
    api.commit_input(end, None, w, cx);
}

#[gpui::test]
fn picker_locale_after_initial_render_preserves_the_date(cx: &mut TestAppContext) {
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_value: Some(single("2026-10-16")),
            locale: Some("en-US".into()),
            ..Default::default()
        },
    );
    assert_eq!(api.display(false), "10/16/2026");
    page.update(cx, |page, cx| {
        page.options.locale = Some("de-DE".into());
        cx.notify();
    });
    redraw(cx);
    assert_eq!(api.display(false), "16.10.2026");
    assert_eq!(api.get_value(), single("2026-10-16"));
}

#[gpui::test]
fn picker_set_locale_refreshes_text_and_mounted_calendar(cx: &mut TestAppContext) {
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_value: Some(single("2026-10-16")),
            locale: Some("en-US".into()),
            default_open: true,
            ..Default::default()
        },
    );
    let heading = api.calendar.get_month();
    assert_eq!(heading.as_deref(), Some("2026-10"));
    page.update(cx, |page, cx| {
        page.options.locale = Some("de-DE".into());
        cx.notify();
    });
    redraw(cx);
    assert!(api.is_open());
    assert_eq!(api.calendar.get_month(), heading);
    assert_eq!(api.display(false), "16.10.2026");
}

#[gpui::test]
fn named_date_commits_on_blur_and_moves_calendar(cx: &mut TestAppContext) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let seen = heard.clone();
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            locale: Some("en-US".into()),
            today: Some("2026-10-16".into()),
            on_value_change: Some(Rc::new(move |value, details| {
                seen.borrow_mut().push((value, details.reason))
            })),
            ..Default::default()
        },
    );
    let input = api.model.borrow().as_ref().unwrap().inputs[0]
        .as_ref()
        .unwrap()
        .clone();
    cx.update(|w, cx| {
        w.activate_window();
        input.focus(w, cx);
        assert!(input.set_value("Dec 3", Default::default(), w, cx));
    });
    redraw(cx);
    assert_eq!(api.get_value(), DatePickerValue::None);
    cx.update(|w, cx| w.blur(cx));
    redraw(cx);
    assert_eq!(api.get_value(), single("2026-12-03"));
    assert_eq!(api.get_month().as_deref(), Some("2026-12"));
    assert_eq!(
        *heard.borrow(),
        [(
            single("2026-12-03"),
            DatePickerValueChangeReason::InputCommit
        )]
    );
}

#[gpui::test]
fn valid_range_end_does_not_discard_an_invalid_start(cx: &mut TestAppContext) {
    let value = range("2026-10-04", "2026-10-12");
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            default_value: Some(value),
            ..Default::default()
        },
    );
    cx.update(|w, cx| {
        type_date(&api, false, "2026-02-30", w, cx);
        type_date(&api, true, "2026-10-15", w, cx);
    });
    assert_eq!(api.get_value(), DatePickerValue::None);
    assert_eq!(api.display(false), "2026-02-30");
    assert!(page.read_with(cx, |view, _| view.picker.state().invalid));
}

#[gpui::test]
fn controlled_empty_range_preserves_the_other_endpoint(cx: &mut TestAppContext) {
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            value: Some(DatePickerValue::None),
            ..Default::default()
        },
    );
    cx.update(|w, cx| {
        type_date(&api, false, "2026-10-14", w, cx);
        type_date(&api, true, "", w, cx);
    });
    assert_eq!(api.get_value(), DatePickerValue::None);
    assert_eq!(
        api.model.borrow().as_ref().unwrap().anchor.as_deref(),
        Some("2026-10-14")
    );
}

#[gpui::test]
fn picker_observer_can_replace_revert_or_echo_a_value(cx: &mut TestAppContext) {
    let original = single("2026-10-16");
    let replacement = single("2026-11-14");
    for observed in [original.clone(), replacement.clone(), single("2026-12-04")] {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let record = seen.clone();
        let (api, page, cx) = mount_picker(
            cx,
            DatePickerOptions {
                value: Some(original.clone()),
                on_value_change: Some(Rc::new(move |value, _| record.borrow_mut().push(value))),
                ..Default::default()
            },
        );
        cx.update(|w, cx| assert!(api.set_value(replacement.clone(), Default::default(), w, cx)));
        assert_eq!(seen.borrow().as_slice(), std::slice::from_ref(&replacement));
        assert_eq!(api.get_value(), original);
        page.update(cx, |page, cx| {
            page.options.value = Some(observed.clone());
            cx.notify();
        });
        redraw(cx);
        assert_eq!(api.get_value(), observed);
        assert_eq!(api.get_month(), observed.first().map(month_of));
    }
}

#[gpui::test]
fn picker_typed_validation_external_value_and_clear(cx: &mut TestAppContext) {
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            locale: Some("de-DE".into()),
            ..Default::default()
        },
    );
    cx.update(|w, cx| {
        type_date(&api, false, "31.11.2026", w, cx);
        assert!(page.read(cx).picker.state().invalid);
        type_date(&api, false, "29.11.2026", w, cx);
        assert_eq!(api.get_value(), single("2026-11-29"));
        assert!(!page.read(cx).picker.state().invalid);
        assert!(api.set_value(single("2026-12-04"), Default::default(), w, cx));
        assert_eq!(api.display(false), "04.12.2026");
        assert!(api.clear(Default::default(), w, cx));
        assert_eq!(api.display(false), "");
        assert!(api.set_value(single("2027-01-03"), Default::default(), w, cx));
        crate::foundation::forms::Control::reset(&super::form::Member(api.clone()), w, cx);
        assert_eq!(api.get_value(), DatePickerValue::None);
    });
}

#[gpui::test]
fn picker_locale_updates_and_keyboard_commits_and_opens(cx: &mut TestAppContext) {
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            locale: Some("en-US".into()),
            ..Default::default()
        },
    );
    page.update(cx, |page, cx| {
        page.options.locale = Some("de-DE".into());
        cx.notify();
    });
    redraw(cx);
    let input = api.model.borrow().as_ref().unwrap().inputs[0]
        .as_ref()
        .unwrap()
        .clone();
    cx.update(|w, cx| {
        w.activate_window();
        input.focus(w, cx);
        assert!(input.set_value("16.10.2026", Default::default(), w, cx));
    });
    cx.simulate_keystrokes("enter alt-down");
    redraw(cx);
    assert_eq!(api.get_value(), single("2026-10-16"));
    assert!(api.is_open());
}

#[gpui::test]
fn picker_bounds_revalidate_held_values_during_range_drafts(cx: &mut TestAppContext) {
    let original = range("2026-10-16", "2026-10-20");
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            default_value: Some(original.clone()),
            ..Default::default()
        },
    );
    cx.update(|w, _| api.input(false, "2026-10-18".into(), w));
    page.update(cx, |page, cx| {
        page.options.max = Some("2026-10-19".into());
        cx.notify();
    });
    redraw(cx);
    assert!(page.read_with(cx, |page, _| page.picker.state().invalid));
    assert_eq!(api.get_value(), original);
    assert_eq!(api.display(false), "2026-10-18");
}

#[gpui::test]
fn picker_empty_popup_uses_today_clamped_to_current_bounds(cx: &mut TestAppContext) {
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            today: Some("2026-10-16".into()),
            ..Default::default()
        },
    );
    for (min, max, expected) in [
        (Some("2027-03-15"), None, "2027-03"),
        (None, Some("2026-07-20"), "2026-07"),
        (None, None, "2026-10"),
    ] {
        page.update(cx, |page, cx| {
            page.options.min = min.map(str::to_owned);
            page.options.max = max.map(str::to_owned);
            cx.notify();
        });
        redraw(cx);
        cx.update(|w, cx| {
            assert!(api.set_open(true, Default::default(), w, cx));
            assert_eq!(api.get_month().as_deref(), Some(expected));
            assert!(api.close(Default::default(), w, cx));
        });
    }
}

#[gpui::test]
fn picker_held_date_tracks_dynamic_validation(cx: &mut TestAppContext) {
    let date = single("2026-10-16");
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_value: Some(date.clone()),
            ..Default::default()
        },
    );
    for bound in [Some("2026-10-20"), None] {
        page.update(cx, |page, cx| {
            page.options.min = bound.map(str::to_owned);
            cx.notify();
        });
        redraw(cx);
        assert_eq!(api.get_value(), date);
        assert_eq!(
            page.read_with(cx, |page, _| page.picker.state().invalid),
            bound.is_some()
        );
    }
}

#[gpui::test]
#[cfg(debug_assertions)]
fn calendar_commits_range_and_restores_focus(cx: &mut TestAppContext) {
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            today: Some("2026-10-14".into()),
            min_days: Some(3),
            ..Default::default()
        },
    );
    let input = api.model.borrow().as_ref().unwrap().inputs[0]
        .as_ref()
        .unwrap()
        .clone();
    cx.update(|w, cx| {
        w.activate_window();
        input.focus(w, cx);
    });
    cx.simulate_keystrokes("alt-down");
    redraw(cx);
    assert!(api.is_open());
    for (day, selector) in [
        (14, "picker-day-2026-10-14"),
        (15, "picker-day-2026-10-15"),
        (16, "picker-day-2026-10-16"),
    ] {
        let bounds = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(bounds.center(), Modifiers::default());
        redraw(cx);
        if day < 16 {
            assert_eq!(api.get_value(), DatePickerValue::None);
            assert!(api.is_open());
        }
    }
    assert_eq!(api.get_value(), range("2026-10-14", "2026-10-16"));
    assert!(!api.is_open());
    cx.update(|w, cx| assert!(input.is_focused(w, cx)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn picker_calendar_and_form_use_the_same_availability(cx: &mut TestAppContext) {
    let unavailable = parse_iso_date("2026-10-16").unwrap();
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_open: true,
            today: Some("2026-10-14".into()),
            unavailable: Rc::new(vec![crate::calendar::DateMatcher::Date(unavailable)]),
            ..Default::default()
        },
    );
    let bounds = cx.debug_bounds("picker-day-2026-10-16").unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    redraw(cx);
    assert_eq!(api.get_value(), DatePickerValue::None);
    cx.update(|w, cx| {
        type_date(&api, false, "2026-10-16", w, cx);
        assert!(page.read(cx).picker.state().invalid);
        assert_eq!(api.get_value(), DatePickerValue::None);
        let member = super::form::Member(api.clone());
        assert!(!crate::foundation::forms::Control::validity(&member).is_valid());
    });
}

#[gpui::test]
fn picker_controlled_typing_reveals_the_input_and_displays_the_owner_value(
    cx: &mut TestAppContext,
) {
    let responses = Rc::new(RefCell::new(Vec::new()));
    let observed = responses.clone();
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            value: Some(single("2026-10-16")),
            on_value_change: Some(Rc::new(move |value, _| observed.borrow_mut().push(value))),
            ..Default::default()
        },
    );
    cx.update(|w, cx| type_date(&api, false, "2026-11-02", w, cx));
    assert_eq!(*responses.borrow(), [single("2026-11-02")]);
    assert_eq!(api.get_value(), single("2026-10-16"));
    page.update(cx, |page, cx| {
        page.options.value = Some(single("2027-01-03"));
        cx.notify();
    });
    redraw(cx);
    assert_eq!(api.get_value(), single("2027-01-03"));
    assert_eq!(api.get_month().as_deref(), Some("2026-11"));
    assert_eq!(api.display(false), "01/03/2027");
}

#[gpui::test]
fn picker_controlled_range_keeps_a_cleared_input_and_the_other_draft_until_owner_updates(
    cx: &mut TestAppContext,
) {
    let original = range("2026-10-14", "2026-10-16");
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            value: Some(original.clone()),
            mode: DatePickerMode::Range,
            ..Default::default()
        },
    );
    cx.update(|w, cx| {
        api.input(true, "2026-10-18".into(), w);
        type_date(&api, false, "", w, cx);
    });
    assert_eq!(api.get_value(), original);
    assert_eq!(api.display(false), "");
    assert_eq!(api.display(true), "10/18/2026");
    page.update(cx, |page, cx| {
        page.options.value = Some(DatePickerValue::None);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(api.display(false), "");
    assert_eq!(api.display(true), "");
    page.update(cx, |page, cx| {
        page.options.value = Some(original);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(api.display(false), "10/14/2026");
    assert_eq!(api.display(true), "10/16/2026");
}

#[gpui::test]
fn picker_controller_rejects_malformed_values_and_restore_bypasses_locks(cx: &mut TestAppContext) {
    use crate::agent::Control;
    let (_, _, cx) = mount_picker(cx, Default::default());
    cx.update(|w, cx| {
        for (disabled, read_only) in [(false, false), (true, false), (false, true)] {
            let picker = cx.new(|cx| {
                DatePicker::new(
                    DatePickerOptions {
                        disabled,
                        read_only,
                        default_value: Some(single("2026-10-16")),
                        ..Default::default()
                    },
                    w,
                    cx,
                )
            });
            picker.update(cx, |picker, cx| {
                for malformed in ["2026-02-30", "25/12/2026", "tomorrow"] {
                    assert!(
                        !picker
                            .api()
                            .set_value(single(malformed), Default::default(), w, cx)
                    );
                }
                if disabled || read_only {
                    assert!(!picker.api().set_value(
                        single("2026-10-20"),
                        Default::default(),
                        w,
                        cx
                    ));
                    picker
                        .restore(&serde_json::json!("2026-10-21"), cx)
                        .unwrap();
                    assert_eq!(picker.api().get_value(), single("2026-10-21"));
                } else {
                    assert!(picker.api().clear(Default::default(), w, cx));
                }
            });
        }
    });
}

#[gpui::test]
fn date_picker_editor_trigger_and_agent_follow_root_and_fieldset_disabling(
    app: &mut TestAppContext,
) {
    use crate::{
        agent::{Access, Agent},
        field::FieldSet,
        page::AgentStep,
    };
    use std::cell::Cell;
    struct Fixture {
        picker: gpui::Entity<DatePicker>,
        options: DatePickerOptions,
        inherited: bool,
        trigger: FocusHandle,
        input_disabled: Cell<bool>,
        trigger_disabled: Cell<bool>,
    }
    impl Render for Fixture {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.picker.update(cx, |picker, cx| {
                picker.configure(self.options.clone(), window, cx);
                let input = DatePickerInput::bind(
                    picker,
                    "date",
                    Default::default(),
                    window,
                    cx,
                    |input, state| {
                        self.input_disabled.set(state.disabled);
                        input.aria_label("Date").w(px(140.))
                    },
                );
                let trigger = DatePickerTrigger::bind(
                    picker,
                    "trigger".into(),
                    self.trigger.clone(),
                    window,
                    cx,
                    |state| {
                        self.trigger_disabled.set(state.disabled);
                        div()
                            .id("trigger")
                            .debug_selector(|| "choose".into())
                            .size(px(36.))
                            .child("Open")
                    },
                );
                FieldSet::new()
                    .disabled(self.inherited)
                    .child(picker.bind("picker", div().child(input).child(trigger)))
            })
        }
    }
    let controller = create_date_picker_controller();
    let opens = Rc::new(Cell::new(0));
    let (view, cx) = app.add_window_view(|w, cx| {
        let count = opens.clone();
        let options = DatePickerOptions {
            controller: Some(controller.clone()),
            default_month: Some("2026-10".into()),
            on_open_change: Some(Rc::new(move |_, _| count.set(count.get() + 1))),
            ..Default::default()
        };
        Fixture {
            picker: cx.new(|cx| DatePicker::new(options.clone(), w, cx)),
            options,
            inherited: true,
            trigger: cx.focus_handle().tab_stop(true),
            input_disabled: Cell::new(false),
            trigger_disabled: Cell::new(false),
        }
    });
    cx.update(|w, _| w.activate_window());
    crate::testing::settle(cx);
    let picker = view.read_with(cx, |page, _| page.picker.clone());
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&picker, Access::Interactive, cx);
        agent
    });
    for (inherited, direct) in [(true, false), (false, false), (false, true), (false, false)] {
        view.update(cx, |page, cx| {
            page.inherited = inherited;
            page.options.disabled = direct;
            cx.notify();
        });
        crate::testing::settle(cx);
        let disabled = inherited || direct;
        view.read_with(cx, |page, cx| {
            assert_eq!(page.input_disabled.get(), disabled);
            assert_eq!(page.trigger_disabled.get(), disabled);
            let model = controller.model.borrow();
            let editor = model.as_ref().unwrap().inputs[0]
                .as_ref()
                .unwrap()
                .editor()
                .unwrap();
            assert_eq!(editor.read(cx).disabled(), disabled);
        });
        if disabled {
            let field = controller
                .model
                .borrow()
                .as_ref()
                .unwrap()
                .input_bounds
                .get()
                .unwrap();
            cx.simulate_click(field.center(), Modifiers::none());
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                let model = controller.model.borrow();
                let input = model.as_ref().unwrap().inputs[0]
                    .as_ref()
                    .unwrap()
                    .editor()
                    .unwrap();
                assert!(!input.read(cx).focus().is_focused(window));
            });
            assert!(!controller.is_open());
        }
        let count = opens.get();
        let at = cx.debug_bounds("choose").unwrap().center();
        cx.simulate_click(at, Modifiers::none());
        crate::testing::settle(cx);
        assert_eq!(controller.is_open(), !disabled);
        assert_eq!(opens.get(), count + usize::from(!disabled));
        if !disabled {
            cx.update(|w, cx| assert!(controller.set_open(false, Default::default(), w, cx)));
            crate::testing::settle(cx);
        }
        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot.len(), 1);
            let state = &snapshot[0].state;
            assert_eq!(state.properties["disabled"], disabled);
            assert_eq!(state.actions.is_empty(), disabled);
            let action = |name: &str, args| AgentStep {
                r#ref: "Date".into(),
                action: name.into(),
                args,
            };
            let result = agent.act(&[action("setValue", vec!["2026-10-17".into()])], cx);
            assert_eq!(result.is_err(), disabled, "{result:?}");
            if !disabled {
                assert_eq!(controller.get_value(), single("2026-10-17"));
                agent.act(&[action("clear", vec![])], cx).unwrap();
            }
            assert_eq!(controller.get_value(), DatePickerValue::None);
        });
    }
}

#[gpui::test]
fn picker_field_disable_closes_calendar_and_preserves_owner_disable(cx: &mut TestAppContext) {
    use crate::field::Field;
    struct Host {
        page: gpui::Entity<Page>,
        disabled: bool,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Field::new()
                .disabled(self.disabled)
                .child(self.page.clone())
        }
    }

    let api = create_date_picker_controller();
    let (host, cx) = cx.add_window_view(|w, cx| Host {
        page: cx.new(|cx| {
            Page::new(
                DatePickerOptions {
                    controller: Some(api.clone()),
                    ..Default::default()
                },
                w,
                cx,
            )
        }),
        disabled: false,
    });
    redraw(cx);
    cx.update(|w, cx| assert!(api.set_open(true, Default::default(), w, cx)));
    redraw(cx);
    host.update(cx, |host, cx| {
        host.disabled = true;
        cx.notify();
    });
    redraw(cx);
    assert!(!api.is_open());
    cx.update(|w, cx| assert!(!api.set_open(true, Default::default(), w, cx)));
    let disabled = host.read_with(cx, |host, cx| {
        use crate::agent::Control;
        let state = host.page.read(cx).picker.inspect();
        state.actions.is_empty() && state.properties["disabled"] == true
    });
    assert!(disabled);
    let child = host.read_with(cx, |host, _| host.page.clone());
    child.update(cx, |page, cx| {
        page.options.disabled = true;
        cx.notify();
    });
    host.update(cx, |host, cx| {
        host.disabled = false;
        cx.notify();
    });
    redraw(cx);
    assert!(child.read_with(cx, |page, _| {
        use crate::agent::Control;
        let state = page.picker.inspect();
        page.picker.state().disabled
            && state.actions.is_empty()
            && page.picker.name().1 == "Due date"
    }));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn picker_preset_selects_clears_and_enforces_availability(cx: &mut TestAppContext) {
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let heard = reasons.clone();
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            today: Some("2026-10-16".into()),
            on_value_change: Some(Rc::new(move |_, details| {
                heard.borrow_mut().push(details.reason)
            })),
            ..Default::default()
        },
    );
    cx.update(|w, cx| assert!(api.set_open(true, Default::default(), w, cx)));
    redraw(cx);
    let preset = cx.debug_bounds("preset-date").unwrap();
    cx.simulate_click(preset.center(), Modifiers::default());
    redraw(cx);
    assert_eq!(api.get_value(), single("2026-10-24"));
    assert!(!api.is_open());
    let clear = cx.debug_bounds("clear-date").unwrap();
    cx.simulate_click(clear.center(), Modifiers::default());
    redraw(cx);
    assert_eq!(api.get_value(), DatePickerValue::None);
    for unavailable in [false, true] {
        page.update(cx, |page, cx| {
            page.options.max = (!unavailable).then(|| "2026-10-20".into());
            if unavailable {
                page.options.unavailable = Rc::new(vec![crate::calendar::DateMatcher::Date(
                    parse_iso_date("2026-10-24").unwrap(),
                )]);
            }
            cx.notify();
        });
        if !api.is_open() {
            cx.update(|w, cx| assert!(api.set_open(true, Default::default(), w, cx)));
        }
        redraw(cx);
        let preset = cx.debug_bounds("preset-date").unwrap();
        cx.simulate_click(preset.center(), Modifiers::default());
        redraw(cx);
        assert_eq!(api.get_value(), DatePickerValue::None);
        assert!(api.is_open());
    }
    assert_eq!(
        *reasons.borrow(),
        [
            DatePickerValueChangeReason::PresetPress,
            DatePickerValueChangeReason::ClearPress
        ]
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn picker_reports_popup_reasons_and_releases_old_calendar_subscriptions(cx: &mut TestAppContext) {
    use DatePickerOpenChangeReason::*;
    let events = Rc::new(RefCell::new(Vec::new()));
    let observed = events.clone();
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            today: Some("2026-10-16".into()),
            on_open_change: Some(Rc::new(move |open, details| {
                observed.borrow_mut().push((open, details.reason))
            })),
            ..Default::default()
        },
    );
    let trigger = cx.debug_bounds("date-picker-trigger").unwrap();
    cx.simulate_click(trigger.center(), Modifiers::default());
    redraw(cx);
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(api.calendar.get_month().is_none());
    cx.simulate_click(trigger.center(), Modifiers::default());
    redraw(cx);
    let day = cx.debug_bounds("picker-day-2026-10-16").unwrap();
    cx.simulate_click(day.center(), Modifiers::default());
    redraw(cx);
    assert_eq!(
        *events.borrow(),
        [
            (true, TriggerPress),
            (false, EscapeKey),
            (true, TriggerPress),
            (false, ItemPress)
        ]
    );
}

#[gpui::test]
fn date_picker_nondismissible_reports_attempts_without_changing_open(cx: &mut TestAppContext) {
    use DatePickerOpenChangeReason::{EscapeKey, FocusOut, Imperative, OutsidePress};

    let attempts = Rc::new(RefCell::new(Vec::new()));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observed_attempts = attempts.clone();
    let observed_changes = changes.clone();
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_open: true,
            dismissible: Some(false),
            on_dismiss_attempt: Some(Rc::new(move |details| {
                observed_attempts.borrow_mut().push(details.reason);
            })),
            on_open_change: Some(Rc::new(move |open, details| {
                observed_changes.borrow_mut().push((open, details.reason));
            })),
            ..Default::default()
        },
    );

    assert!(api.is_open());
    cx.update(|window, cx| {
        for reason in [EscapeKey, OutsidePress, FocusOut] {
            assert!(!api.set_open(
                false,
                DatePickerChangeOptions {
                    reason: Some(reason),
                    ..Default::default()
                },
                window,
                cx,
            ));
            assert!(api.is_open(), "{reason:?} closed the picker");
        }
    });
    assert_eq!(
        *attempts.borrow(),
        [
            DatePickerDismissReason::EscapeKey,
            DatePickerDismissReason::OutsidePress,
        ]
    );
    assert!(changes.borrow().is_empty());

    cx.update(|window, cx| assert!(api.set_open(false, Default::default(), window, cx)));
    assert!(!api.is_open());
    assert_eq!(*changes.borrow(), [(false, Imperative)]);
    assert_eq!(attempts.borrow().len(), 2);
}

#[gpui::test]
fn date_picker_default_dismissible_accepts_escape(cx: &mut TestAppContext) {
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_open: true,
            ..Default::default()
        },
    );

    assert!(api.is_open());
    cx.update(|window, cx| {
        assert!(api.set_open(
            false,
            DatePickerChangeOptions {
                reason: Some(DatePickerOpenChangeReason::EscapeKey),
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    assert!(!api.is_open());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn reselecting_the_held_range_closes_the_picker_without_a_value_event(cx: &mut TestAppContext) {
    let value = range("2026-10-14", "2026-10-16");
    let changes = Rc::new(Cell::new(0));
    let calls = changes.clone();
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_value: Some(value.clone()),
            default_open: true,
            mode: DatePickerMode::Range,
            on_value_change: Some(Rc::new(move |_, _| calls.set(calls.get() + 1))),
            ..Default::default()
        },
    );
    assert!(api.is_open());
    for selector in ["picker-day-2026-10-14", "picker-day-2026-10-16"] {
        let bounds = cx.debug_bounds(selector).unwrap();
        cx.simulate_click(bounds.center(), Modifiers::default());
        redraw(cx);
        if selector.ends_with("14") {
            assert_eq!(api.display(false), "10/14/2026");
            assert_eq!(api.display(true), "");
            assert_eq!(api.get_value(), value);
            assert!(api.is_open());
        }
    }
    assert_eq!(api.get_value(), value);
    assert!(!api.is_open());
    assert_eq!(changes.get(), 0);
}

#[gpui::test]
fn date_picker_agent_sets_date_without_items_or_opening_calendar(cx: &mut TestAppContext) {
    use crate::agent::Control;
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_month: Some("2026-11".into()),
            ..Default::default()
        },
    );
    cx.update(|w, cx| {
        let page = page.read(cx);
        let state = page.picker.inspect();
        assert_eq!(page.picker.name(), ("date-picker", "Due date"));
        assert!(state.items.is_empty());
        assert!(!state.properties.contains_key("note"));
        let args = [serde_json::json!("2026-12-01")];
        let date_picker = DatePicker {
            api: page.picker.api.clone(),
            window: page.picker.window,
        };
        super::agent::run(&date_picker, "setValue", &args, w, cx).unwrap();
    });
    assert_eq!(api.get_value(), single("2026-12-01"));
    assert!(!api.is_open());
}

#[gpui::test]
fn range_date_picker_agent_requires_both_endpoints(cx: &mut TestAppContext) {
    use crate::agent::Control;
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            ..Default::default()
        },
    );
    cx.update(|w, cx| {
        let page = page.read(cx);
        let date_picker = DatePicker {
            api: page.picker.api.clone(),
            window: page.picker.window,
        };
        assert!(
            date_picker.inspect().properties["note"]
                .as_str()
                .unwrap()
                .contains("[start, end]")
        );
        let single = [serde_json::json!("2030-03-12")];
        assert!(
            super::agent::run(&date_picker, "setValue", &single, w, cx)
                .unwrap_err()
                .contains("[start, end]")
        );
        assert_eq!(api.get_value(), DatePickerValue::None);
        let both = [serde_json::json!(["2030-03-12", "2030-03-14"])];
        super::agent::run(&date_picker, "setValue", &both, w, cx).unwrap();
        assert_eq!(date_picker.inspect().value, both[0]);
    });
    assert!(!api.is_open());
}

#[gpui::test]
fn date_picker_native_div_trigger_opens_on_enter(cx: &mut TestAppContext) {
    let (api, page, cx) = mount_picker(cx, Default::default());
    cx.update(|w, cx| {
        w.activate_window();
        page.read(cx).trigger.clone().focus(w, cx);
    });
    redraw(cx);
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(api.is_open());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn replacing_an_open_date_range_discards_the_calendar_anchor(cx: &mut TestAppContext) {
    let replacement = range("2026-10-20", "2026-10-21");
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_month: Some("2026-10".into()),
            default_open: true,
            mode: DatePickerMode::Range,
            close_on_select: false,
            ..Default::default()
        },
    );
    let start = cx.debug_bounds("picker-day-2026-10-14").unwrap().center();
    cx.simulate_click(start, Modifiers::default());
    redraw(cx);
    cx.update(|window, cx| {
        assert!(api.set_value(replacement.clone(), Default::default(), window, cx));
    });
    redraw(cx);
    let next = cx.debug_bounds("picker-day-2026-10-16").unwrap().center();
    cx.simulate_click(next, Modifiers::default());
    redraw(cx);
    assert_eq!(api.get_value(), replacement);
    assert_eq!(
        api.model.borrow().as_ref().unwrap().anchor.as_deref(),
        Some("2026-10-16")
    );
}

#[gpui::test]
fn controlled_date_reveal_waits_and_honors_the_month_callback(cx: &mut TestAppContext) {
    for controlled_month in [false, true] {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let calls = seen.clone();
        let (api, page, cx) = mount_picker(
            cx,
            DatePickerOptions {
                default_month: Some("2026-11".into()),
                month: controlled_month.then(|| "2026-11".into()),
                value: Some(single("2026-10-16")),
                on_month_change: Some(Rc::new(move |month, details| {
                    if month == "2026-12" {
                        details.cancel();
                    }
                    calls.borrow_mut().push(month);
                })),
                ..Default::default()
            },
        );
        let replacement = single("2026-12-16");
        assert_eq!(api.get_month().as_deref(), Some("2026-11"));
        cx.update(|window, cx| {
            assert!(api.set_value(replacement.clone(), Default::default(), window, cx));
        });
        assert!(seen.borrow().is_empty());
        assert_eq!(api.get_month().as_deref(), Some("2026-11"));
        page.update(cx, |page, cx| {
            page.options.value = Some(replacement.clone());
            cx.notify();
        });
        redraw(cx);
        assert_eq!(api.get_value(), replacement);
        assert_eq!(seen.borrow()[0].as_str(), "2026-12");
        assert_eq!(seen.borrow().len(), 1);
        assert_eq!(api.get_month().as_deref(), Some("2026-11"));
    }
}

#[gpui::test]
#[cfg(debug_assertions)]
fn selected_preset_reveals_its_date_without_a_value_change(cx: &mut TestAppContext) {
    let changes = Rc::new(Cell::new(0));
    let calls = changes.clone();
    let value = single("2026-10-24");
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_value: Some(value.clone()),
            default_open: true,
            close_on_select: false,
            on_value_change: Some(Rc::new(move |_, _| calls.set(calls.get() + 1))),
            ..Default::default()
        },
    );
    cx.update(|window, cx| {
        assert!(api.set_month("2026-11".into(), Default::default(), window, cx));
    });
    redraw(cx);
    let preset = cx.debug_bounds("preset-date").unwrap().center();
    cx.simulate_click(preset, Modifiers::default());
    redraw(cx);
    assert_eq!(api.get_month().as_deref(), Some("2026-10"));
    assert_eq!(api.get_value(), value);
    assert_eq!(changes.get(), 0);
    assert!(api.is_open());
}

#[gpui::test]
fn revealing_a_date_already_on_the_second_month_keeps_the_first_month(cx: &mut TestAppContext) {
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_month: Some("2026-10".into()),
            months: Some(2),
            ..Default::default()
        },
    );
    cx.update(|window, cx| {
        assert!(api.set_value(single("2026-11-16"), Default::default(), window, cx));
    });
    assert_eq!(api.get_month().as_deref(), Some("2026-10"));
    assert_eq!(api.get_value(), single("2026-11-16"));
}

#[gpui::test]
fn sheet_picker_stays_nonmodal_on_open(cx: &mut TestAppContext) {
    let controller = create_date_picker_controller();
    let (_, cx) = cx.add_window_view(|window, cx| {
        Page::new(
            DatePickerOptions {
                controller: Some(controller.clone()),
                presentation: Some(Presentation::Sheet),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    redraw(cx);
    let trigger = cx.debug_bounds("date-picker-trigger").unwrap();
    cx.simulate_click(trigger.center(), Modifiers::default());
    redraw(cx);
    assert!(controller.is_open());
    let state = controller.popup.state();
    assert_eq!(state.presentation, Presentation::Sheet);
    assert_eq!(state.modal, Modal::None);
}

#[gpui::test]
fn typed_dates_reveal_only_the_committed_endpoint_outside_the_page(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let seen = changes.clone();
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            default_month: Some("2026-10".into()),
            months: Some(2),
            page_by: CalendarPageBy::Page,
            locale: Some("en-US".into()),
            on_month_change: Some(Rc::new(move |month, details| {
                seen.borrow_mut().push((month, details.reason))
            })),
            ..Default::default()
        },
    );
    cx.update(|window, cx| {
        type_date(&api, false, "2026-11-20", window, cx);
        assert_eq!(api.get_month().as_deref(), Some("2026-10"));
        assert_eq!(api.display(false), "11/20/2026");
        type_date(&api, true, "2027-01-02", window, cx);
        assert_eq!(api.get_value(), range("2026-11-20", "2027-01-02"));
        assert_eq!(api.get_month().as_deref(), Some("2026-12"));
    });
    assert_eq!(
        *changes.borrow(),
        [("2026-12".into(), DatePickerMonthChangeReason::InputCommit)]
    );
}

#[gpui::test]
fn picker_opens_to_the_bounded_selection_only_after_owner_acceptance(cx: &mut TestAppContext) {
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            value: Some(single("2026-03-01")),
            min: Some("2026-05-04".into()),
            default_month: Some("2026-10".into()),
            open: Some(false),
            ..Default::default()
        },
    );
    assert_eq!(api.get_month().as_deref(), Some("2026-10"));
    cx.update(|window, cx| {
        assert!(api.next(Default::default(), window, cx));
        assert!(api.set_open(true, Default::default(), window, cx));
        assert_eq!(api.get_month().as_deref(), Some("2026-11"));
    });
    page.update(cx, |page, cx| {
        page.options.open = Some(true);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(api.get_month().as_deref(), Some("2026-05"));
}

#[gpui::test]
fn picker_page_steps_saturate_forward_with_imperative_reasons(cx: &mut TestAppContext) {
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            default_month: Some("2026-10".into()),
            months: Some(usize::MAX),
            page_by: CalendarPageBy::Page,
            on_month_change: Some(Rc::new(|_, details| {
                assert_eq!(details.reason, DatePickerMonthChangeReason::Imperative)
            })),
            ..Default::default()
        },
    );
    cx.update(|window, cx| {
        assert!(api.next(Default::default(), window, cx));
        assert_eq!(api.get_month().as_deref(), Some("9999-12"));
        assert!(!api.next(Default::default(), window, cx));
    });
}

#[gpui::test]
fn picker_form_distinguishes_omitted_and_empty_defaults_and_submits_empty_ends(
    cx: &mut TestAppContext,
) {
    use crate::foundation::forms::{Control, FormData};
    let changes = Rc::new(RefCell::new(Vec::new()));
    let seen = changes.clone();
    let value = range("2026-10-03", "2026-10-05");
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            name: Some("dates".into()),
            value: Some(value.clone()),
            on_value_change: Some(Rc::new(move |value, details| {
                seen.borrow_mut().push((value, details.reason))
            })),
            ..Default::default()
        },
    );
    let member = form::Member(api.clone());
    cx.update(|window, cx| member.reset(window, cx));
    assert!(changes.borrow().is_empty());
    page.update(cx, |page, cx| {
        page.options.default_value = Some(DatePickerValue::None);
        cx.notify();
    });
    redraw(cx);
    cx.update(|window, cx| member.reset(window, cx));
    assert_eq!(api.get_value(), value);
    assert_eq!(
        *changes.borrow(),
        [(DatePickerValue::None, DatePickerValueChangeReason::Reset)]
    );
    page.update(cx, |page, cx| {
        page.options.value = Some(DatePickerValue::None);
        cx.notify();
    });
    redraw(cx);
    let mut data = FormData::default();
    member.entries(&mut data);
    assert_eq!(
        data.iter()
            .map(|(key, v)| (key.as_str(), v.as_text().unwrap().as_str()))
            .collect::<Vec<_>>(),
        [("dates", ""), ("dates", "")]
    );
}

#[gpui::test]
fn picker_range_trigger_names_both_held_dates_and_invalid_end_receives_focus(
    cx: &mut TestAppContext,
) {
    use crate::foundation::forms::Control;
    let (api, _, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            value: Some(range("2026-10-16", "2026-10-20")),
            max: Some("2026-10-19".into()),
            locale: Some("en-US".into()),
            ..Default::default()
        },
    );
    cx.simulate_accessibility_activation();
    redraw(cx);
    cx.update(|window, cx| {
        let tree = window.debug_a11y_tree_json().unwrap();
        assert!(
            tree.contains("Choose dates, Friday, October 16, 2026 to Tuesday, October 20, 2026"),
            "{tree}"
        );
        let member = form::Member(api.clone());
        assert!(!member.validity().is_valid());
        member.focus(window, cx);
        assert!(
            api.model.borrow().as_ref().unwrap().inputs[1]
                .as_ref()
                .unwrap()
                .is_focused(window, cx)
        );
    });
}

#[gpui::test]
fn picker_range_controller_and_typed_end_obey_the_same_limits(cx: &mut TestAppContext) {
    let value = range("2026-10-20", "2026-10-23");
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            default_value: Some(value.clone()),
            min_days: Some(3),
            max_days: Some(5),
            ..Default::default()
        },
    );
    cx.update(|window, cx| {
        assert!(!api.set_value(
            range("2026-10-20", "2026-10-21"),
            Default::default(),
            window,
            cx
        ));
        for text in ["2026-10-10", "2026-10-30"] {
            type_date(&api, true, text, window, cx);
            assert_eq!(api.get_value(), value);
            assert!(page.read(cx).picker.state().invalid);
        }
        type_date(&api, true, "2026-10-22", window, cx);
        assert!(!page.read(cx).picker.state().invalid);
        assert_eq!(api.get_value(), range("2026-10-20", "2026-10-22"));
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn picker_range_preset_tracks_live_limits_and_accessible_selection(cx: &mut TestAppContext) {
    let (api, page, cx) = mount_picker(
        cx,
        DatePickerOptions {
            mode: DatePickerMode::Range,
            max_days: Some(7),
            default_open: true,
            close_on_select: false,
            today: Some("2026-10-16".into()),
            ..Default::default()
        },
    );
    cx.simulate_accessibility_activation();
    redraw(cx);
    let press = |cx: &mut VisualTestContext| {
        let preset = cx.debug_bounds("preset-date").unwrap();
        cx.simulate_click(preset.center(), Modifiers::default());
        redraw(cx);
    };
    press(cx);
    assert_eq!(api.get_value(), DatePickerValue::None);
    assert!(api.is_open());
    page.update(cx, |page, cx| {
        page.options.max_days = Some(8);
        cx.notify();
    });
    redraw(cx);
    press(cx);
    assert_eq!(api.get_value(), range("2026-10-09", "2026-10-16"));
    assert!(api.is_open());
    cx.update(|window, _| {
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        assert!(
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|node| node["aria"]["label"] == "Preset" && node["aria"]["toggled"] == "True")
        );
    });
}
