use super::layout::transfer;
use super::*;
use gpui::{
    Context, MouseButton, Render, Styled, TestAppContext, VisualTestContext, div, prelude::*,
};

struct View(ResizableOptions);

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Resizable::with_options(self.0.clone())
            .flex()
            .w(px(208.))
            .h(px(60.))
            .child(
                ResizablePanel::with_props(ResizablePanelProps {
                    id: "first".into(),
                    min_size: Some(20.0.into()),
                    max_size: Some(75.0.into()),
                    ..Default::default()
                })
                .with_state(|panel, state| panel.w(px(state.size * 2.))),
            )
            .child(ResizableHandle::new().w(px(8.)).h_full())
            .child(
                ResizablePanel::new("second")
                    .with_state(|panel, state| panel.w(px(state.size * 2.))),
            )
    }
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, app| window.draw(app).clear(app));
    cx.run_until_parked();
    cx.update(|window, app| window.draw(app).clear(app));
}

#[gpui::test]
fn unchanged_panel_props_preserve_the_layout_without_proposing_a_resize(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let changes = Rc::new(Cell::new(0));
    let count = changes.clone();
    let (view, cx) = app.add_window_view(|_, _| Dynamic {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![40., 60.]),
            on_layout_change: Some(Rc::new(move |_, _| count.set(count.get() + 1))),
            ..Default::default()
        },
        minimum: px(80.).into(),
        width: px(208.),
        collapsed: None,
        handle_disabled: false,
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
    let api = controller.0.instance().unwrap();
    let solves = api.constraint_solves.get();
    assert!(solves > 0);
    view.update(cx, |_, cx| cx.notify());
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
    assert_eq!(api.constraint_solves.get(), solves);
    assert_eq!(changes.get(), 0);
}

#[gpui::test]
fn outside_press_does_not_start_a_drag_in_either_group(app: &mut TestAppContext) {
    struct TwoGroups {
        controls: [ResizableController; 2],
        outside_presses: Rc<Cell<usize>>,
    }

    impl Render for TwoGroups {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let outside_presses = self.outside_presses.clone();
            div()
                .flex()
                .flex_col()
                .children(self.controls.iter().enumerate().map(|(index, control)| {
                    Resizable::with_options(ResizableOptions {
                        controller: Some(control.clone()),
                        default_layout: Some(vec![40., 60.]),
                        ..Default::default()
                    })
                    .id(index)
                    .flex()
                    .w(px(208.))
                    .h(px(60.))
                    .child(ResizablePanel::new("first"))
                    .child(ResizableHandle::new().w(px(8.)).h_full())
                    .child(ResizablePanel::new("second"))
                }))
                .child(
                    div()
                        .id("outside")
                        .debug_selector(|| "outside-resize-groups".to_owned())
                        .w(px(208.))
                        .h(px(24.))
                        .on_mouse_down(MouseButton::Left, move |_, _, _| {
                            outside_presses.set(outside_presses.get() + 1);
                        }),
                )
        }
    }

    let controls = [create_resizable_controller(), create_resizable_controller()];
    let outside_presses = Rc::new(Cell::new(0));
    let (_, cx) = app.add_window_view(|_, _| TwoGroups {
        controls: controls.clone(),
        outside_presses: outside_presses.clone(),
    });
    redraw(cx);
    let at = cx.debug_bounds("outside-resize-groups").unwrap().center();
    let lookups = controls.each_ref().map(|controller| {
        controller
            .0
            .instance()
            .unwrap()
            .press_boundary_lookups
            .get()
    });
    cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
    assert_eq!(outside_presses.get(), 1);
    for (controller, before) in controls.iter().zip(lookups) {
        let instance = controller.0.instance().unwrap();
        assert_eq!(instance.press_boundary_lookups.get(), before);
        assert!(instance.drag.borrow().is_none());
        assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
    }
    cx.simulate_mouse_up(at, MouseButton::Left, Default::default());
}

#[gpui::test]
fn mounted_handle_move_reads_each_lock_at_most_twice(app: &mut TestAppContext) {
    struct Group(ResizableController, usize);

    impl Render for Group {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Resizable::with_options(ResizableOptions {
                controller: Some(self.0.clone()),
                ..Default::default()
            })
            .w(px(600.))
            .h(px(44.))
            .flex()
            .children((0..self.1).flat_map(|index| {
                [
                    Some(ResizablePanel::new(format!("panel-{index}")).into_any_element()),
                    (index + 1 < self.1).then(|| {
                        ResizableHandle::new()
                            .w(px(1.))
                            .h_full()
                            .flex_none()
                            .into_any_element()
                    }),
                ]
                .into_iter()
                .flatten()
            }))
        }
    }

    for count in [10, 200] {
        let controller = create_resizable_controller();
        let (_, cx) = app.add_window_view(|_, _| Group(controller.clone(), count));
        redraw(cx);
        let instance = controller.0.instance().unwrap();
        let before = controller.get_layout().unwrap();
        let handles = instance.ctx.parts().all("handle");
        assert_eq!(handles.len(), count - 1);
        let start = handles[0].bounds().unwrap().center();
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.update(|_, cx| {
            assert!(instance.drag.borrow().is_some());
            instance.lock_reads.set(0);
            instance.drag_to(start + gpui::point(px(5.), px(0.)), cx);
            let reads = instance.lock_reads.get();
            assert!(
                reads >= count - 1 && reads <= 2 * (count - 1),
                "{reads} reads for {count} panels"
            );
            assert!(controller.get_layout().unwrap()[0] > before[0]);
        });
        cx.simulate_mouse_up(start, MouseButton::Left, Default::default());
    }
}

#[test]
fn resizable_resolves_native_units_and_clamps_bounds() {
    let limit = Constraints::of(
        &ResizablePanelProps {
            min_size: Some(ResizableSize::Pixels(px(80.))),
            max_size: Some(ResizableSize::Rems(10.)),
            ..Default::default()
        },
        px(400.),
        px(16.),
    );
    assert_eq!((limit.min, limit.max), (20., 40.));
    let middle = Constraints::of(&ResizablePanelProps::default(), px(400.), px(16.));
    assert_eq!(
        constrain(vec![10., 90.], &[limit, middle]),
        Some(vec![20., 80.])
    );
}

#[test]
fn constrained_splitter_cascades_into_the_next_panel() {
    let limits = [
        Constraints {
            min: 0.,
            max: 100.,
            collapsed: None,
            default: None,
        },
        Constraints {
            min: 20.,
            max: 100.,
            collapsed: None,
            default: None,
        },
        Constraints {
            min: 0.,
            max: 100.,
            collapsed: None,
            default: None,
        },
    ];
    assert_eq!(
        transfer(&[40., 30., 30.], &limits, 0, 20., 1.),
        [60., 20., 20.]
    );
}

#[test]
fn resizable_splitter_bounds_and_collapse_thresholds() {
    let limits = [
        Constraints {
            min: 20.,
            max: 100.,
            collapsed: Some(5.),
            default: None,
        },
        Constraints {
            min: 0.,
            max: 100.,
            collapsed: None,
            default: None,
        },
    ];
    assert_eq!(transfer(&[30., 70.], &limits, 0, -15., 0.5), [20., 80.]);
    assert_eq!(transfer(&[30., 70.], &limits, 0, -20., 0.5), [5., 95.]);
    let open = limits[1];
    let limits = [
        Constraints {
            collapsed: Some(0.),
            ..limits[0]
        },
        open,
    ];
    for (from, delta, threshold, to) in [
        (30., -19., 0.5, 20.),
        (30., -21., 0.5, 0.),
        (0., 9., 0.5, 0.),
        (0., 11., 0.5, 20.),
        (20., -1., 1., 0.),
        (0., 1., 1., 20.),
        (30., 0., 0.5, 30.),
    ] {
        assert_eq!(
            transfer(&[from, 100. - from], &limits, 0, delta, threshold),
            [to, 100. - to]
        );
    }
    let capped = [Constraints { max: 30., ..open }, open];
    assert_eq!(transfer(&[30., 70.], &capped, 0, 10., 0.5), [30., 70.]);
    assert_eq!(transfer(&[30., 70.], &capped, 1, 10., 0.5), [30., 70.]);
}

#[gpui::test]
fn resizable_pointer_clamps_cancels_and_commits_once(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let committed = Rc::new(RefCell::new(Vec::new()));
    let writes = committed.clone();
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![50., 50.]),
            on_layout_change: Some(Rc::new(|_, details| {
                assert!(matches!(details.event, Some(InputEvent::MouseMove(_))));
            })),
            on_layout_commit: Some(Rc::new(move |layout, details| {
                assert!(matches!(details.event, Some(InputEvent::MouseUp(_))));
                writes.borrow_mut().push((layout.to_vec(), details.reason))
            })),
            ..Default::default()
        })
    });
    redraw(cx);
    let start = cx.update(|window, _| {
        window.activate_window();
        let instance = controller.0.instance().unwrap();
        instance.ctx.parts().all("handle")[0]
            .bounds()
            .unwrap()
            .center()
    });
    let end = start + gpui::point(px(90.), px(0.));
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    assert!(
        controller.0.instance().unwrap().drag.borrow().is_some(),
        "{start:?}"
    );
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.update(|window, app| window.simulate_next_frame(app));
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![75., 25.]));
    cx.simulate_keystrokes("escape");
    assert_eq!(controller.get_layout(), Some(vec![50., 50.]));
    assert!(committed.borrow().is_empty());
    redraw(cx);
    cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    assert_eq!(controller.get_layout(), Some(vec![75., 25.]));
    assert_eq!(
        committed.borrow().as_slice(),
        &[(vec![75., 25.], ResizableLayoutChangeReason::Drag)]
    );
}

#[gpui::test]
fn repeated_splitter_keys_commit_one_observation_on_release(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let commits = Rc::new(RefCell::new(Vec::new()));
    let writes = commits.clone();
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            on_layout_commit: Some(Rc::new(move |layout, details| {
                writes.borrow_mut().push((layout.to_vec(), details.reason))
            })),
            ..Default::default()
        })
    });
    redraw(cx);
    cx.update(|window, app| {
        let instance = controller.0.instance().unwrap();
        let handle = instance.ctx.parts().all("handle").pop().unwrap();
        handle.focus().focus(window, app);
    });
    cx.simulate_keystrokes("end");
    cx.update(|window, cx| {
        use gpui::InputEvent as _;
        window.dispatch_event(
            gpui::KeyUpEvent {
                keystroke: gpui::Keystroke::parse("end").unwrap(),
            }
            .to_platform_input(),
            cx,
        );
    });
    assert_eq!(controller.get_layout(), Some(vec![75., 25.]));
    assert_eq!(
        commits.borrow().as_slice(),
        &[(vec![75., 25.], ResizableLayoutChangeReason::StepKey)]
    );
}

#[gpui::test]
fn layout_filter_can_veto_assignment_drag_and_constraints(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            on_layout_change: Some(Rc::new(|_, details| details.cancel())),
            ..Default::default()
        })
    });
    redraw(cx);
    assert!(!cx.update(|_, cx| controller.set_layout(vec![70., 30.], Default::default(), cx)));
    cx.simulate_mouse_down(
        gpui::point(px(104.), px(20.)),
        MouseButton::Left,
        Default::default(),
    );
    cx.simulate_mouse_move(
        gpui::point(px(120.), px(20.)),
        MouseButton::Left,
        Default::default(),
    );
    cx.simulate_mouse_up(
        gpui::point(px(120.), px(20.)),
        MouseButton::Left,
        Default::default(),
    );
    assert_eq!(controller.get_layout(), Some(vec![50., 50.]));
}

#[test]
fn splitter_fits_scaled_bounds_and_collapsed_layouts() {
    let open = Constraints {
        min: 0.,
        max: 100.,
        collapsed: None,
        default: None,
    };
    let folded = Constraints {
        min: 20.,
        max: 100.,
        collapsed: Some(0.),
        default: None,
    };
    assert_eq!(constrain(vec![1., 3.], &[open, open]), Some(vec![25., 75.]));
    assert_eq!(
        constrain(vec![60., 0.], &[open, folded]),
        Some(vec![100., 0.])
    );
    assert_eq!(
        constrain(vec![0., 50., 50.], &[folded, open, open]),
        Some(vec![0., 50., 50.])
    );
    assert_eq!(constrain(vec![0., 0.], &[open, open]), Some(vec![100., 0.]));
    assert_eq!(
        constrain(vec![50., 50.], &[Constraints { max: 30., ..open }, open]),
        Some(vec![30., 70.])
    );
    let open = Constraints { max: 70., ..open };
    assert_eq!(
        constrain(vec![100., 0.], &[open, folded]),
        Some(vec![70., 30.])
    );
    let limited = Constraints { max: 90., ..open };
    let folded = Constraints { min: 30., ..folded };
    assert_eq!(
        constrain(vec![100., 0.], &[limited, folded]),
        Some(vec![100., 0.])
    );
}

#[gpui::test]
fn saved_layout_restores_only_for_the_same_panel_order(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let saved = Rc::new(RefCell::new(BTreeMap::new()));
    let read = saved.clone();
    let write = saved.clone();
    let storage = ResizableStorage::new(
        move |key, _| read.borrow().get(key).cloned(),
        move |key, layout, _| {
            write.borrow_mut().insert(key.to_string(), layout);
            true
        },
    );
    let mut options = ResizableOptions {
        controller: Some(controller.clone()),
        auto_save_id: Some("fixture".into()),
        storage: Some(storage),
        ..Default::default()
    };
    let (_, cx) = app.add_window_view(|_, _| View(options.clone()));
    redraw(cx);
    assert!(cx.update(|_, cx| controller.set_layout(vec![70., 30.], Default::default(), cx)));
    let key = resizable_storage_key("fixture");
    assert_eq!(key, "ui-sdk-resizable:fixture");
    let stored = saved.borrow().get(&key).unwrap().clone();
    assert_eq!(
        serde_json::from_str::<BTreeMap<String, Vec<f32>>>(&stored).unwrap(),
        BTreeMap::from([("first,second".into(), vec![70., 30.])])
    );
    options.controller = Some(create_resizable_controller());
    let (_, cx) = app.add_window_view(|_, _| View(options.clone()));
    redraw(cx);
    assert_eq!(
        options.controller.unwrap().get_layout(),
        Some(vec![70., 30.])
    );
}

#[gpui::test]
fn resizable_panel_resize_uses_the_adjacent_splitter(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            ..Default::default()
        })
    });
    redraw(cx);
    assert!(cx.update(|_, cx| controller.resize("first", 60., Default::default(), cx)));
    assert_eq!(controller.get_layout(), Some(vec![60., 40.]));
    assert!(cx.update(|_, cx| controller.resize("second", 45., Default::default(), cx)));
    assert_eq!(controller.get_layout(), Some(vec![55., 45.]));
}

#[gpui::test]
fn resizable_controlled_layout_applies_owner_changes_without_proposal(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let proposals = Rc::new(Cell::new(0));
    let captured = proposals.clone();
    let (view, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            layout: Some(vec![30., 70.]),
            on_layout_change: Some(Rc::new(move |_, _| captured.set(captured.get() + 1))),
            ..Default::default()
        })
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![30., 70.]));
    view.update(cx, |view, cx| {
        view.0.layout = Some(vec![45., 55.]);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![45., 55.]));
    assert_eq!(proposals.get(), 0);
}

#[gpui::test]
fn controlled_splitter_commits_only_when_owner_applies_latest_drag(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let requested = Rc::new(RefCell::new(Vec::<Vec<f32>>::new()));
    let writes = requested.clone();
    let committed = Rc::new(RefCell::new(Vec::<Vec<f32>>::new()));
    let commits = committed.clone();
    let clock = app.background_executor.clone();
    let (view, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            layout: Some(vec![50., 50.]),
            on_layout_change: Some(Rc::new(move |layout, _| {
                writes.borrow_mut().push(layout.to_vec())
            })),
            on_layout_commit: Some(Rc::new(move |layout, _| {
                commits.borrow_mut().push(layout.to_vec())
            })),
            ..Default::default()
        })
    });
    redraw(cx);
    let start = cx.update(|window, _| {
        window.activate_window();
        controller.0.instance().unwrap().ctx.parts().all("handle")[0]
            .bounds()
            .unwrap()
            .center()
    });
    let end = start + gpui::point(px(20.), px(0.));
    let drag = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    };
    drag(cx);
    assert_eq!(requested.borrow().as_slice(), &[vec![60., 40.]]);
    assert!(committed.borrow().is_empty());
    clock.advance_clock(std::time::Duration::from_millis(101));
    cx.run_until_parked();
    assert!(committed.borrow().is_empty());

    drag(cx);
    assert_eq!(requested.borrow().last(), Some(&vec![60., 40.]));
    view.update(cx, |view, cx| {
        view.0.layout = requested.borrow().last().cloned();
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![60., 40.]));
    assert_eq!(committed.borrow().as_slice(), &[vec![60., 40.]]);
    clock.advance_clock(std::time::Duration::from_millis(101));
    cx.run_until_parked();
    assert_eq!(committed.borrow().len(), 1);
}

struct Dynamic {
    options: ResizableOptions,
    minimum: ResizableSize,
    width: Pixels,
    collapsed: Option<ResizableSize>,
    handle_disabled: bool,
}
impl Render for Dynamic {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Resizable::with_options(self.options.clone())
            .flex()
            .w(self.width)
            .h(px(60.))
            .child(
                ResizablePanel::with_props(ResizablePanelProps {
                    id: "first".into(),
                    min_size: Some(self.minimum),
                    collapsed_size: self.collapsed,
                    collapsible: self.collapsed.is_some(),
                    ..Default::default()
                })
                .with_state(|panel, state| panel.w(px(state.size * 2.))),
            )
            .child(
                ResizableHandle::with_props(ResizableHandleProps {
                    disabled: self.handle_disabled,
                })
                .w(px(8.))
                .h_full()
                .flex_shrink_0(),
            )
            .child(
                ResizablePanel::new("second")
                    .with_state(|panel, state| panel.w(px(state.size * 2.))),
            )
    }
}

#[gpui::test]
fn controlled_bounds_are_proposed_once_per_update(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let deliveries = proposals.clone();
    let (view, cx) = app.add_window_view(|_, _| Dynamic {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            layout: Some(vec![30., 70.]),
            on_layout_change: Some(Rc::new(move |layout, detail| {
                deliveries
                    .borrow_mut()
                    .push((layout.to_vec(), detail.reason))
            })),
            ..Default::default()
        },
        minimum: 20.0.into(),
        width: px(208.),
        collapsed: None,
        handle_disabled: false,
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![30., 70.]));
    assert!(proposals.borrow().is_empty());
    view.update(cx, |view, cx| {
        view.minimum = ResizableSize::Pixels(px(80.));
        cx.notify();
    });
    redraw(cx);
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![30., 70.]));
    assert_eq!(
        proposals.borrow().as_slice(),
        &[(vec![40., 60.], ResizableLayoutChangeReason::Resize)]
    );
    view.update(cx, |view, cx| {
        view.minimum = 50.0.into();
        cx.notify();
    });
    redraw(cx);
    assert_eq!(
        proposals.borrow().last(),
        Some(&(vec![50., 50.], ResizableLayoutChangeReason::Resize))
    );
    assert_eq!(proposals.borrow().len(), 2);
    view.update(cx, |view, cx| {
        view.options.layout = Some(vec![50., 50.]);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![50., 50.]));
    assert_eq!(proposals.borrow().len(), 2);
}

#[test]
fn handle_bounds_match_individual_moves_with_locked_and_collapsed_panels() {
    let open = Constraints {
        min: 0.,
        max: 100.,
        collapsed: None,
        default: None,
    };
    let limits = [
        open,
        Constraints {
            min: 12.,
            max: 50.,
            ..open
        },
        open,
    ];
    let collapsible = Constraints {
        min: 10.,
        max: 60.,
        collapsed: Some(0.),
        ..open
    };
    assert_eq!(
        layout::handle_bounds(
            &[30., 70.],
            &[collapsible, Constraints { min: 30., ..open }],
            &[],
            0
        ),
        (0., 60.)
    );
    assert_eq!(
        layout::handle_bounds(
            &[30., 70.],
            &[
                Constraints { min: 10., ..open },
                Constraints { min: 50., ..open }
            ],
            &[],
            0
        ),
        (10., 50.)
    );
    let locks = [false, true];
    assert_eq!(
        all_handle_bounds(&[30., 30., 40.], &limits, &locks),
        [(10., 48.), (30., 30.)]
    );
    assert_eq!(
        all_handle_bounds(&[30., 30., 40.], &limits, &[false, false])[0].1,
        88.
    );
    let fold = Constraints {
        min: 20.,
        collapsed: Some(0.),
        ..open
    };
    assert_eq!(
        all_handle_bounds(&[30., 70.], &[fold, open], &[]),
        [(0., 100.)]
    );
    let under = Constraints { min: 10., ..open };
    assert_eq!(
        all_handle_bounds(&[5., 95.], &[under, open], &[]),
        [(10., 100.)]
    );

    let mut seed = 7_u64;
    let mut random = || {
        seed = (seed * 16807) % 2147483647;
        (seed % 100) as f32 / 100.
    };
    for count in 2..9 {
        for round in 0..80 {
            let limits = (0..count)
                .map(|index| {
                    let min = (15. * random()).round();
                    let max = min + ((100. - min) * (0.65 + 0.35 * random())).round();
                    let collapsed = (round % 3 == 0 && index % 2 == 0).then_some(0.);
                    Constraints {
                        min,
                        max: max.min(100.),
                        collapsed,
                        ..open
                    }
                })
                .collect::<Vec<_>>();
            let sizes = constrain((0..count).map(|_| 100. * random()).collect(), &limits).unwrap();
            let locks = (0..count - 1).map(|_| random() < 0.3).collect::<Vec<_>>();
            let all = all_handle_bounds(&sizes, &limits, &locks);
            for (index, actual) in all.iter().copied().enumerate() {
                let expected = layout::handle_bounds(&sizes, &limits, &locks, index);
                assert!(
                    (actual.0 - expected.0).abs() < 0.00002
                        && (actual.1 - expected.1).abs() < 0.00002,
                    "index {index}, sizes {sizes:?}, locks {locks:?}: {actual:?} != {expected:?}"
                );
            }
        }
    }
}

#[test]
fn default_sizes_and_panel_identity_preserve_share_after_insertion_and_removal() {
    let open = Constraints {
        min: 0.,
        max: 100.,
        collapsed: None,
        default: None,
    };
    let forty = Constraints {
        default: Some(40.),
        ..open
    };
    assert_eq!(layout::defaults(&[forty, open, open]), [40., 30., 30.]);
    assert!(layout::same(&layout::defaults(&[open; 3]), &[100. / 3.; 3]));
    let twenty = Constraints {
        default: Some(20.),
        ..open
    };
    let a = SharedString::from("a");
    let b = SharedString::from("b");
    let c = SharedString::from("c");
    assert_eq!(
        layout::carry(
            &[a.clone(), b.clone()],
            &[25., 75.],
            &[a.clone(), b.clone(), c.clone()],
            &[open, open, twenty]
        ),
        [20., 60., 20.]
    );
    assert_eq!(
        layout::carry(
            &[a.clone(), b.clone(), c],
            &[20., 60., 20.],
            &[a, b],
            &[open, open]
        ),
        [25., 75.]
    );
}

#[gpui::test]
fn mounted_panels_keep_sizes_by_id_across_reorder_and_replacement(app: &mut TestAppContext) {
    struct Panels {
        controller: ResizableController,
        order: [&'static str; 2],
    }

    impl Render for Panels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Resizable::with_options(ResizableOptions {
                controller: Some(self.controller.clone()),
                default_layout: Some(vec![25., 75.]),
                ..Default::default()
            })
            .flex()
            .w(px(308.))
            .h(px(60.))
            .child(ResizablePanel::new(self.order[0]))
            .child(ResizableHandle::new().w(px(8.)))
            .child(ResizablePanel::with_props(ResizablePanelProps {
                id: self.order[1].into(),
                default_size: (self.order[1] == "c").then_some(20.0.into()),
                ..Default::default()
            }))
        }
    }

    let controller = create_resizable_controller();
    let (view, cx) = app.add_window_view(|_, _| Panels {
        controller: controller.clone(),
        order: ["a", "b"],
    });
    let frame = |window: &mut Window, cx: &mut App| {
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    };
    cx.update(frame);
    assert_eq!(controller.get_layout().unwrap(), vec![25., 75.]);
    for (order, expected) in [(["b", "a"], [75., 25.]), (["b", "c"], [80., 20.])] {
        view.update(cx, |view, cx| {
            view.order = order;
            cx.notify();
        });
        cx.update(frame);
        assert_eq!(controller.get_layout().unwrap(), expected);
    }
}

#[gpui::test]
fn malformed_or_refused_storage_does_not_lose_a_layout_change(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let storage = ResizableStorage::new(|_, _| Some("{".into()), |_, _, _| false);
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            storage: Some(storage),
            auto_save_id: Some("fixture".into()),
            ..Default::default()
        })
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![50., 50.]));
    assert!(cx.update(|_, cx| controller.set_layout(vec![55., 45.], Default::default(), cx)));
    assert_eq!(controller.get_layout(), Some(vec![55., 45.]));
}

struct Observed {
    options: ResizableOptions,
    panels: Rc<RefCell<BTreeMap<SharedString, ResizablePanelState>>>,
    handles: Rc<RefCell<BTreeMap<usize, ResizableHandleState>>>,
    locked: bool,
}
impl Render for Observed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let panel = |id: &'static str, collapsible: bool| {
            let states = self.panels.clone();
            ResizablePanel::with_props(ResizablePanelProps {
                id: id.into(),
                collapsible,
                min_size: collapsible.then_some(20.0.into()),
                ..Default::default()
            })
            .with_state(move |panel, state| {
                states.borrow_mut().insert(id.into(), *state);
                panel.w(px(state.size * 3.))
            })
        };
        let handle = |index| {
            let states = self.handles.clone();
            ResizableHandle::with_props(ResizableHandleProps {
                disabled: index == 1 && self.locked,
            })
            .with_state(move |handle, state| {
                states.borrow_mut().insert(index, *state);
                handle.w(px(8.)).h_full()
            })
        };
        Resizable::with_options(self.options.clone())
            .flex()
            .w(px(316.))
            .h(px(60.))
            .child(panel("a", false))
            .child(handle(0))
            .child(panel("b", true))
            .child(handle(1))
            .child(panel("c", false))
    }
}

#[gpui::test]
fn mounted_parts_update_sizes_drag_hover_and_collapse(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let panels = Rc::new(RefCell::new(BTreeMap::new()));
    let handles = Rc::new(RefCell::new(BTreeMap::new()));
    let (view, cx) = app.add_window_view(|_, _| Observed {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![30., 30., 40.]),
            ..Default::default()
        },
        panels: panels.clone(),
        handles: handles.clone(),
        locked: false,
    });
    redraw(cx);
    let first = cx.update(|window, _| {
        window.activate_window();
        controller.0.instance().unwrap().ctx.parts().all("handle")[0]
            .bounds()
            .unwrap()
            .center()
    });
    let free = controller.0.instance().unwrap().ctx.store().get().ranges[0].1;
    view.update(cx, |view, cx| {
        view.locked = true;
        cx.notify();
    });
    redraw(cx);
    cx.simulate_mouse_move(first, None, Default::default());
    redraw(cx);
    assert!(handles.borrow()[&0].hovering);
    assert!(handles.borrow()[&1].disabled);
    assert!(controller.0.instance().unwrap().ctx.store().get().ranges[0].1 < free);

    cx.simulate_mouse_down(first, MouseButton::Left, Default::default());
    let end = first + gpui::point(px(15.), px(0.));
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    redraw(cx);
    assert!(handles.borrow()[&0].dragging);
    assert!(!handles.borrow()[&1].dragging);
    assert_eq!(panels.borrow()["a"].size, 35.);
    assert_eq!(panels.borrow()["b"].size, 25.);
    assert_eq!(panels.borrow()["c"].size, 40.);
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    redraw(cx);
    assert!(!handles.borrow()[&0].dragging);
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(panels.borrow()["b"].collapsed);
    assert_eq!(panels.borrow()["b"].size, 0.);
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(!panels.borrow()["b"].collapsed);
    assert_eq!(panels.borrow()["b"].size, 25.);
}

#[gpui::test]
fn pixel_minimum_tracks_native_panel_space(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let events = Rc::new(RefCell::new(Vec::new()));
    let heard = events.clone();
    let (view, cx) = app.add_window_view(|_, _| Dynamic {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![40., 60.]),
            on_layout_change: Some(Rc::new(move |layout, details| {
                heard.borrow_mut().push((layout.to_vec(), details.reason))
            })),
            ..Default::default()
        },
        minimum: px(80.).into(),
        width: px(208.),
        collapsed: None,
        handle_disabled: false,
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
    assert!(events.borrow().is_empty());
    view.update(cx, |view, cx| {
        view.width = px(168.);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![50., 50.]));
    assert_eq!(
        events.borrow().as_slice(),
        &[(vec![50., 50.], ResizableLayoutChangeReason::Resize)]
    );
    view.update(cx, |view, cx| {
        view.width = px(208.);
        view.minimum = px(120.).into();
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![60., 40.]));
    assert_eq!(
        events.borrow().last(),
        Some(&(vec![60., 40.], ResizableLayoutChangeReason::Resize))
    );
}

#[test]
fn splitter_conserves_space_and_obeys_minimum_and_collapse_capacity() {
    let open = Constraints {
        min: 0.,
        max: 100.,
        collapsed: None,
        default: None,
    };
    let floor = Constraints { min: 20., ..open };
    assert_eq!(
        transfer(&[30., 70.], &[open, open], 0, 10., 0.5),
        [40., 60.]
    );
    assert_eq!(
        transfer(&[30., 70.], &[open, open], 0, -10., 0.5),
        [20., 80.]
    );
    assert_eq!(
        transfer(&[30., 70.], &[floor, open], 0, -25., 0.5),
        [20., 80.]
    );
    let collapsible = Constraints {
        collapsed: Some(0.),
        ..floor
    };
    let limited = Constraints { max: 75., ..open };
    assert_eq!(
        transfer(&[30., 70.], &[collapsible, limited], 0, -25., 0.5),
        [25., 75.]
    );
    let collapsible = Constraints {
        min: 30.,
        ..collapsible
    };
    let donor = Constraints { min: 80., ..open };
    assert_eq!(
        transfer(&[0., 100.], &[collapsible, donor], 0, 40., 0.5),
        [0., 100.]
    );
}

#[test]
fn disabled_splitter_bounds_and_moves_stop_at_fixed_handles() {
    let open = Constraints {
        min: 0.,
        max: 100.,
        collapsed: None,
        default: None,
    };
    let floor = Constraints { min: 20., ..open };
    let limits = [open, floor, open, open];
    let sizes = [20., 30., 30., 20.];
    let locked = [false, true];
    assert_eq!(transfer(&sizes, &limits, 0, 30., 0.5), [50., 20., 10., 20.]);
    assert_eq!(
        transfer_locked(&sizes, &limits, &locked, 0, 30., 0.5),
        [30., 20., 30., 20.]
    );
    assert_eq!(
        transfer_locked(&sizes, &limits, &locked, 2, -40., 0.5),
        [20., 30., 0., 50.]
    );
    assert_eq!(
        transfer_locked(&[20., 30., 0., 50.], &limits, &locked, 2, -5., 0.5),
        [20., 30., 0., 50.]
    );
    assert_eq!(
        layout::handle_bounds(&[20., 30., 50.], &limits[..3], &locked, 0),
        (0., 30.)
    );
    assert_eq!(
        layout::handle_bounds(&[20., 30., 50.], &limits[..3], &[], 0),
        (0., 80.)
    );
}

struct Axis {
    options: ResizableOptions,
    reversed: bool,
}
impl Render for Axis {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let vertical = self.options.orientation == ResizableOrientation::Vertical;
        let root = Resizable::with_options(self.options.clone())
            .flex()
            .w(px(208.))
            .h(px(208.));
        let root = if vertical {
            root.flex_col()
        } else if self.reversed {
            root.flex_row_reverse()
        } else {
            root.flex_row()
        };
        let panel = |id: &'static str| {
            ResizablePanel::new(id).with_state(move |panel, state| {
                if vertical {
                    panel.h(px(state.size * 2.)).w_full()
                } else {
                    panel.w(px(state.size * 2.)).h_full()
                }
            })
        };
        let handle = ResizableHandle::new().flex_shrink_0();
        let handle = if vertical {
            handle.h(px(8.)).w_full()
        } else {
            handle.w(px(8.)).h_full()
        };
        root.child(panel("a")).child(handle).child(panel("b"))
    }
}

#[gpui::test]
fn resizable_native_arrows_follow_axis_and_rtl(app: &mut TestAppContext) {
    for (orientation, reversed, key, expected) in [
        (ResizableOrientation::Horizontal, false, "right", 51.),
        (ResizableOrientation::Horizontal, true, "right", 49.),
        (ResizableOrientation::Horizontal, false, "down", 50.),
        (ResizableOrientation::Vertical, false, "down", 51.),
        (ResizableOrientation::Vertical, false, "shift-up", 40.),
    ] {
        let controller = create_resizable_controller();
        let (_, cx) = app.add_window_view(|_, _| Axis {
            options: ResizableOptions {
                orientation,
                controller: Some(controller.clone()),
                ..Default::default()
            },
            reversed,
        });
        redraw(cx);
        cx.update(|window, cx| {
            controller.0.instance().unwrap().ctx.parts().all("handle")[0]
                .focus()
                .focus(window, cx)
        });
        cx.simulate_keystrokes(key);
        assert_eq!(
            controller.get_layout(),
            Some(vec![expected, 100. - expected])
        );
    }
}

#[gpui::test]
fn splitter_touch_emits_live_layout_and_commits_on_release(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let commits = Rc::new(RefCell::new(Vec::new()));
    let c = changes.clone();
    let d = commits.clone();
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            on_layout_change: Some(Rc::new(move |layout, details| {
                c.borrow_mut().push((layout.to_vec(), details.source))
            })),
            on_layout_commit: Some(Rc::new(move |layout, details| {
                d.borrow_mut().push((layout.to_vec(), details.source))
            })),
            ..Default::default()
        })
    });
    redraw(cx);
    let at = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
        .bounds()
        .unwrap()
        .center();
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Moved] {
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            phase,
            position: if phase == gpui::TouchPhase::Started {
                at
            } else {
                at + gpui::point(px(20.), px(0.))
            },
            ..Default::default()
        });
    }
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(controller.get_layout(), Some(vec![60., 40.]));
    assert_eq!(
        changes.borrow().as_slice(),
        &[(vec![60., 40.], ChangeSource::Touch)]
    );
    assert!(commits.borrow().is_empty());
    cx.simulate_event(gpui::TouchEvent {
        id: gpui::TouchId(1),
        phase: gpui::TouchPhase::Ended,
        position: at + gpui::point(px(20.), px(0.)),
        ..Default::default()
    });
    assert_eq!(
        commits.borrow().as_slice(),
        &[(vec![60., 40.], ChangeSource::Touch)]
    );
}

#[gpui::test]
fn mounted_collapse_reconciles_current_bounds_and_restores_expanded_size(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let (view, cx) = app.add_window_view(|_, _| Dynamic {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![40., 60.]),
            ..Default::default()
        },
        minimum: 20.0.into(),
        width: px(208.),
        collapsed: Some(0.0.into()),
        handle_disabled: false,
    });
    redraw(cx);
    cx.update(|_, cx| {
        assert!(controller.collapse("first", Default::default(), cx));
        assert!(controller.is_collapsed("first"));
    });
    assert_eq!(controller.get_layout(), Some(vec![0., 100.]));
    view.update(cx, |view, cx| {
        view.collapsed = Some(10.0.into());
        cx.notify();
    });
    redraw(cx);
    assert!(controller.is_collapsed("first"));
    assert_eq!(controller.get_layout(), Some(vec![10., 90.]));
    cx.update(|_, cx| assert!(controller.expand("first", Default::default(), cx)));
    assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
}

#[gpui::test]
fn changing_bounds_and_space_during_drag_fits_the_next_move_and_release(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let results = Rc::new(RefCell::new(Vec::new()));
    let seen = results.clone();
    let (view, cx) = app.add_window_view(|_, _| Dynamic {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![20., 80.]),
            on_layout_change: Some(Rc::new(move |layout, details| {
                seen.borrow_mut().push((layout.to_vec(), details.reason))
            })),
            ..Default::default()
        },
        minimum: 10.0.into(),
        width: px(208.),
        collapsed: None,
        handle_disabled: false,
    });
    redraw(cx);
    let at = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
        .bounds()
        .unwrap()
        .center();
    cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
    view.update(cx, |view, cx| {
        view.minimum = 40.0.into();
        cx.notify();
    });
    redraw(cx);
    assert!(results.borrow().is_empty());
    let moved = at + gpui::point(px(10.), px(0.));
    cx.simulate_mouse_move(moved, MouseButton::Left, Default::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
    view.update(cx, |view, cx| {
        view.minimum = ResizableSize::Pixels(px(80.));
        view.width = px(168.);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
    cx.simulate_mouse_up(moved, MouseButton::Left, Default::default());
    assert_eq!(controller.get_layout(), Some(vec![50., 50.]));
    assert_eq!(
        results.borrow().as_slice(),
        &[
            (vec![40., 60.], ResizableLayoutChangeReason::Drag),
            (vec![50., 50.], ResizableLayoutChangeReason::Drag),
        ]
    );
}

#[gpui::test]
fn disabling_group_or_handle_finishes_drag_and_saves_new_bounds_once(app: &mut TestAppContext) {
    for group in [false, true] {
        let controller = create_resizable_controller();
        let commits = Rc::new(RefCell::new(Vec::new()));
        let committed = commits.clone();
        let saves = Rc::new(Cell::new(0));
        let saved = saves.clone();
        let (view, cx) = app.add_window_view(|_, _| Dynamic {
            options: ResizableOptions {
                controller: Some(controller.clone()),
                default_layout: Some(vec![20., 80.]),
                on_layout_commit: Some(Rc::new(move |layout, _| {
                    committed.borrow_mut().push(layout.to_vec())
                })),
                auto_save_id: Some("disable-drag".into()),
                storage: Some(ResizableStorage::new(
                    |_, _| None,
                    move |_, _, _| {
                        saved.set(saved.get() + 1);
                        true
                    },
                )),
                ..Default::default()
            },
            minimum: 10.0.into(),
            width: px(208.),
            collapsed: None,
            handle_disabled: false,
        });
        redraw(cx);
        let at = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
            .bounds()
            .unwrap()
            .center();
        cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
        let moved = at + gpui::point(px(10.), px(0.));
        cx.simulate_mouse_move(moved, MouseButton::Left, Default::default());
        cx.update(|window, cx| window.simulate_next_frame(cx));
        assert_eq!(controller.get_layout(), Some(vec![25., 75.]));
        view.update(cx, |view, cx| {
            view.minimum = 40.0.into();
            view.options.disabled = group;
            view.handle_disabled = !group;
            cx.notify();
        });
        redraw(cx);
        let api = controller.0.instance().unwrap();
        assert!(api.drag.borrow().is_none());
        assert!(!api.ctx.store().get().state.dragging);
        cx.simulate_mouse_move(
            at + gpui::point(px(100.), px(0.)),
            MouseButton::Left,
            Default::default(),
        );
        cx.simulate_mouse_up(moved, MouseButton::Left, Default::default());
        assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
        assert_eq!(commits.borrow().as_slice(), &[vec![40., 60.]]);
        assert_eq!(saves.get(), 1);
    }
}

#[gpui::test]
fn disabled_handle_locks_agent_layout_but_allows_explicit_resize(app: &mut TestAppContext) {
    struct Fixed(ResizableOptions);
    impl Render for Fixed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Resizable::with_options(self.0.clone())
                .flex()
                .w(px(208.))
                .h(px(60.))
                .child(ResizablePanel::new("first").with_state(|p, s| p.w(px(s.size * 2.))))
                .child(
                    ResizableHandle::with_props(ResizableHandleProps { disabled: true })
                        .w(px(8.))
                        .h_full(),
                )
                .child(ResizablePanel::new("second").with_state(|p, s| p.w(px(s.size * 2.))))
        }
    }
    let controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| {
        Fixed(ResizableOptions {
            controller: Some(controller.clone()),
            ..Default::default()
        })
    });
    redraw(cx);
    assert!(cx.update(|_, cx| controller.resize("first", 25., Default::default(), cx)));
    assert_eq!(controller.get_layout(), Some(vec![25., 75.]));
    assert!(!cx.update(
        |_, cx| crate::kernel::with_source(Some(ChangeSource::Agent), || {
            controller.set_layout(vec![50., 50.], Default::default(), cx)
        })
    ));
    assert_eq!(controller.get_layout(), Some(vec![25., 75.]));
    assert!(cx.update(|_, cx| controller.set_layout(vec![50., 50.], Default::default(), cx)));
}

#[gpui::test]
fn disabled_handle_separates_agent_actions_from_owner_commands_with_events(
    app: &mut TestAppContext,
) {
    let controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| Dynamic {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![40., 60.]),
            ..Default::default()
        },
        minimum: 20.0.into(),
        width: px(208.),
        collapsed: Some(0.0.into()),
        handle_disabled: true,
    });
    redraw(cx);
    let options = || ChangeOptions {
        reason: None,
        event: Some(InputEvent::Key(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held: false,
            prefer_character_input: false,
        })),
    };
    cx.update(|_, cx| {
        assert!(!crate::kernel::with_source(ChangeSource::Agent, || {
            controller.collapse("first", options(), cx)
        }));
        assert!(controller.collapse("first", options(), cx));
        assert_eq!(controller.get_layout(), Some(vec![0., 100.]));
        assert!(!crate::kernel::with_source(ChangeSource::Agent, || {
            controller.expand("first", options(), cx)
        }));
        assert!(controller.expand("first", options(), cx));
        assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
    });
}

#[gpui::test]
fn explicit_and_inherited_disabling_block_resizable_drag_and_agent_layout(
    app: &mut TestAppContext,
) {
    use crate::{
        agent::{Access, Agent},
        field::FieldSet,
        page::AgentStep,
    };
    use serde_json::json;

    struct Split {
        controller: ResizableController,
        inherited: bool,
        cap: Option<ResizableSize>,
        proposals: Rc<RefCell<Vec<(ChangeSource, ResizableLayoutChangeReason)>>>,
        disabled: bool,
        handle_disabled: Rc<Cell<Option<bool>>>,
    }

    impl Render for Split {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let proposals = self.proposals.clone();
            let handle_disabled = self.handle_disabled.clone();
            FieldSet::new()
                .disabled(self.inherited && self.disabled)
                .child(
                    Resizable::with_options(ResizableOptions {
                        controller: Some(self.controller.clone()),
                        on_layout_change: Some(Rc::new(move |_, details| {
                            proposals
                                .borrow_mut()
                                .push((details.source, details.reason));
                        })),
                        default_layout: Some(vec![40., 60.]),
                        disabled: !self.inherited && self.disabled,
                        ..Default::default()
                    })
                    .flex()
                    .w(px(208.))
                    .h(px(60.))
                    .child(
                        ResizablePanel::with_props(ResizablePanelProps {
                            id: "first".into(),
                            min_size: Some(20.0.into()),
                            collapsible: true,
                            collapsed_size: Some(0.0.into()),
                            ..Default::default()
                        })
                        .with_state(|panel, state| panel.w(px(state.size * 2.))),
                    )
                    .child(ResizableHandle::new().with_state(move |handle, state| {
                        handle_disabled.set(Some(state.disabled));
                        handle.w(px(8.)).h_full()
                    }))
                    .child(
                        ResizablePanel::with_props(ResizablePanelProps {
                            id: "second".into(),
                            max_size: self.cap,
                            ..Default::default()
                        })
                        .with_state(|panel, state| panel.w(px(state.size * 2.))),
                    ),
                )
        }
    }

    for inherited in [true, false] {
        let controller = create_resizable_controller();
        let handle_disabled = Rc::new(Cell::new(None));
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = app.add_window_view(|_, _| Split {
            controller: controller.clone(),
            inherited,
            cap: None,
            proposals: proposals.clone(),
            disabled: true,
            handle_disabled: handle_disabled.clone(),
        });
        cx.update(|window, _| window.activate_window());
        redraw(cx);
        let binding = cx.new(|_| controller.clone());
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(8);
            agent.track(&binding, Access::Interactive, cx);
            agent
        });
        let step = |action: &str, arg| AgentStep {
            r#ref: "resizable".into(),
            action: action.into(),
            args: vec![arg],
        };
        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            let state = &snapshot[0].state;
            assert_eq!(state.properties["disabled"], true);
            assert!(state.actions.is_empty());
            assert!(
                agent
                    .act(&[step("setLayout", json!([45, 55]))], cx)
                    .is_err()
            );
            assert!(agent.act(&[step("collapse", json!("first"))], cx).is_err());
        });
        let drag = |cx: &mut VisualTestContext| {
            let at = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
                .bounds()
                .unwrap()
                .center();
            let end = at + gpui::point(px(10.), px(0.));
            cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
            cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
            redraw(cx);
        };

        assert_eq!(handle_disabled.get(), Some(true), "inherited={inherited}");
        drag(cx);
        assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
        assert!(!cx.update(
            |_, cx| crate::kernel::with_source(Some(ChangeSource::Agent), || {
                controller.set_layout(vec![45., 55.], Default::default(), cx)
            })
        ));
        assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
        assert!(proposals.borrow().is_empty());
        assert!(cx.update(|_, cx| controller.set_layout(vec![45., 55.], Default::default(), cx)));
        redraw(cx);
        assert_eq!(controller.get_layout(), Some(vec![45., 55.]));

        view.update(cx, |view, cx| {
            view.disabled = false;
            cx.notify();
        });
        redraw(cx);
        assert_eq!(handle_disabled.get(), Some(false), "inherited={inherited}");
        drag(cx);
        let layout = controller.get_layout().unwrap();
        proposals.borrow_mut().clear();
        assert!(layout[0] > 45. && layout[1] < 55., "{layout:?}");
        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            let state = &snapshot[0].state;
            assert_eq!(state.properties["disabled"], false);
            assert_eq!(state.actions, ["setLayout", "collapse", "expand"]);
            assert_eq!(state.properties["layout"], json!(layout));
            assert!(
                agent
                    .act(&[step("setLayout", json!(["45", 55]))], cx)
                    .is_err()
            );
            assert!(agent.act(&[step("collapse", json!(2))], cx).is_err());
            agent
                .act(&[step("setLayout", json!([35, 65]))], cx)
                .unwrap();
            agent.act(&[step("collapse", json!(0))], cx).unwrap();
            assert_eq!(controller.get_layout(), Some(vec![0., 100.]));
            agent.act(&[step("expand", json!("first"))], cx).unwrap();
            assert_eq!(controller.get_layout(), Some(vec![35., 65.]));
        });
        let expected = (ChangeSource::Agent, ResizableLayoutChangeReason::Imperative);
        assert_eq!(*proposals.borrow(), [expected; 3]);
        view.update(cx, |view, cx| {
            view.cap = Some(75.0.into());
            cx.notify();
        });
        redraw(cx);
        agent.update(cx, |agent, cx| {
            assert!(agent.act(&[step("collapse", json!(0))], cx).is_err());
        });
        assert_eq!(controller.get_layout(), Some(vec![35., 65.]));
        assert_eq!(proposals.borrow().len(), 3);
    }
}

#[gpui::test]
fn controlled_panel_sizes_wait_for_matching_count_and_keep_owner_values(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let (view, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            layout: Some(vec![10., 90.]),
            ..Default::default()
        })
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![10., 90.]));
    view.update(cx, |v, cx| {
        v.0.layout = Some(vec![30., 40., 30.]);
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![10., 90.]));
}

#[gpui::test]
fn a_bad_storage_entry_does_not_erase_other_panel_sets(app: &mut TestAppContext) {
    let data = Rc::new(RefCell::new(SharedString::from(
        r#"{"first,second":[35,65],"another":null,"a,b":[40,60]}"#,
    )));
    let read = data.clone();
    let write = data.clone();
    let controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            auto_save_id: Some("editor".into()),
            storage: Some(ResizableStorage::new(
                move |_, _| Some(read.borrow().clone()),
                move |_, value, _| {
                    write.replace(value);
                    true
                },
            )),
            ..Default::default()
        })
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![35., 65.]));
    cx.update(|_, cx| assert!(controller.resize("first", 45., Default::default(), cx)));
    let saved: serde_json::Value = serde_json::from_str(&data.borrow()).unwrap();
    assert_eq!(saved["a,b"], serde_json::json!([40, 60]));
    assert_eq!(saved["first,second"][0].as_f64(), Some(45.));
}

fn collapsible_group(controller: &ResizableController) -> Dynamic {
    Dynamic {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![40., 60.]),
            ..Default::default()
        },
        minimum: 20.0.into(),
        width: px(208.),
        collapsed: Some(0.0.into()),
        handle_disabled: false,
    }
}

#[gpui::test]
fn collapsed_drag_remembers_the_start_and_ignores_unrelated_keys(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| collapsible_group(&controller));
    redraw(cx);
    let handle = controller
        .0
        .instance()
        .unwrap()
        .ctx
        .parts()
        .all("handle")
        .pop()
        .unwrap();
    let at = handle.bounds().unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
    assert!(
        controller
            .0
            .instance()
            .unwrap()
            .ctx
            .store()
            .get()
            .state
            .dragging
    );
    for offset in [-30., -80.] {
        cx.simulate_mouse_move(
            at + gpui::point(px(offset), px(0.)),
            MouseButton::Left,
            Default::default(),
        );
        cx.update(|window, cx| window.simulate_next_frame(cx));
    }
    cx.simulate_mouse_up(
        at - gpui::point(px(80.), px(0.)),
        MouseButton::Left,
        Default::default(),
    );
    assert_eq!(controller.get_layout(), Some(vec![0., 100.]));
    assert!(controller.is_collapsed(0));
    cx.simulate_keystrokes("enter");
    assert_eq!(controller.get_layout(), Some(vec![40., 60.]));
    for key in ["ctrl-enter", "alt-enter", "cmd-enter", "pageup", "pagedown"] {
        cx.simulate_keystrokes(key);
        assert_eq!(controller.get_layout(), Some(vec![40., 60.]), "{key}");
    }
}

#[gpui::test]
fn escape_restores_with_live_bounds_and_commits_the_difference_once(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let commits = Rc::new(RefCell::new(Vec::new()));
    let recorded = commits.clone();
    let (view, cx) = app.add_window_view(|_, _| {
        let mut group = collapsible_group(&controller);
        group.options.on_layout_commit = Some(Rc::new(move |layout, _| {
            recorded.borrow_mut().push(layout.to_vec())
        }));
        group
    });
    redraw(cx);
    let at = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
        .bounds()
        .unwrap()
        .center();
    let end = at + gpui::point(px(60.), px(0.));
    cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    view.update(cx, |v, cx| {
        v.minimum = 50.0.into();
        cx.notify();
    });
    redraw(cx);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    assert_eq!(controller.get_layout(), Some(vec![50., 50.]));
    assert_eq!(*commits.borrow(), [vec![50., 50.]]);
}

#[gpui::test]
fn native_panel_flex_uses_the_measured_content_box_and_padded_handle(app: &mut TestAppContext) {
    struct Padded(ResizableController);
    impl Render for Padded {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Resizable::with_options(ResizableOptions {
                controller: Some(self.0.clone()),
                ..Default::default()
            })
            .flex()
            .w(px(222.))
            .h(px(80.))
            .px(px(10.))
            .child(ResizablePanel::with_props(ResizablePanelProps {
                id: "start".into(),
                default_size: Some(px(60.).into()),
                min_size: Some(ResizableSize::Rems(1.)),
                ..Default::default()
            }))
            .child(ResizableHandle::new().w(px(2.)).h_full())
            .child(ResizablePanel::new("end"))
        }
    }
    let controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| Padded(controller.clone()));
    redraw(cx);
    let api = controller.0.instance().unwrap();
    let widths = || {
        api.ctx
            .parts()
            .all("panel")
            .iter()
            .map(|p| p.bounds().unwrap().size.width)
            .collect::<Vec<_>>()
    };
    assert_eq!(widths(), [px(60.), px(140.)]);
    assert_eq!(controller.get_layout(), Some(vec![30., 70.]));
    let at =
        api.ctx.parts().all("handle")[0].bounds().unwrap().center() + gpui::point(px(4.), px(0.));
    let end = at + gpui::point(px(2.), px(0.));
    cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    redraw(cx);
    assert_eq!(widths(), [px(62.), px(138.)]);
    assert!(cx.update(|_, cx| controller.resize(1, px(80.), Default::default(), cx)));
    redraw(cx);
    assert_eq!(widths(), [px(120.), px(80.)]);
    assert!(!cx.update(|_, cx| controller.resize(2, px(50.), Default::default(), cx)));
}

#[gpui::test]
fn host_touch_cancel_keeps_the_last_move_unlike_escape(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let commits = Rc::new(RefCell::new(Vec::new()));
    let seen = commits.clone();
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            on_layout_commit: Some(Rc::new(move |layout, details| {
                seen.borrow_mut().push((layout.to_vec(), details.source))
            })),
            ..Default::default()
        })
    });
    redraw(cx);
    let at = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
        .bounds()
        .unwrap()
        .center();
    for (phase, x) in [
        (gpui::TouchPhase::Started, 8.),
        (gpui::TouchPhase::Moved, 28.),
        (gpui::TouchPhase::Cancelled, 28.),
    ] {
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            phase,
            position: at + gpui::point(px(x), px(0.)),
            ..Default::default()
        });
        cx.update(|window, cx| window.simulate_next_frame(cx));
    }
    assert_eq!(controller.get_layout(), Some(vec![60., 40.]));
    assert_eq!(*commits.borrow(), [(vec![60., 40.], ChangeSource::Touch)]);
}

#[gpui::test]
fn simultaneous_bounds_make_one_proposal_and_drag_veto_keeps_the_owner_layout(
    app: &mut TestAppContext,
) {
    struct BoundsGroup {
        options: ResizableOptions,
        changed: bool,
    }
    impl Render for BoundsGroup {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Resizable::with_options(self.options.clone())
                .flex()
                .w(px(208.))
                .h(px(60.))
                .child(ResizablePanel::with_props(ResizablePanelProps {
                    id: "a".into(),
                    min_size: Some(if self.changed { 40. } else { 10. }.into()),
                    ..Default::default()
                }))
                .child(ResizableHandle::new().w(px(8.)).h_full())
                .child(ResizablePanel::with_props(ResizablePanelProps {
                    id: "b".into(),
                    max_size: self.changed.then_some(50.0.into()),
                    ..Default::default()
                }))
        }
    }
    for dragging in [false, true] {
        let controller = create_resizable_controller();
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let (view, cx) = app.add_window_view(|_, _| BoundsGroup {
            options: ResizableOptions {
                controller: Some(controller.clone()),
                default_layout: dragging.then_some(vec![20., 80.]),
                layout: (!dragging).then_some(vec![20., 80.]),
                on_layout_change: Some(Rc::new(move |sizes, details| {
                    log.borrow_mut().push((sizes.to_vec(), details.reason));
                    if dragging {
                        details.cancel();
                    }
                })),
                on_layout_commit: Some(Rc::new(|_, _| panic!("unaccepted layout committed"))),
                ..Default::default()
            },
            changed: false,
        });
        redraw(cx);
        let at = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
            .bounds()
            .unwrap()
            .center();
        if dragging {
            cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
        }
        view.update(cx, |v, cx| {
            v.changed = true;
            cx.notify();
            assert!(events.borrow().is_empty());
        });
        redraw(cx);
        let reason = if dragging {
            assert!(events.borrow().is_empty());
            cx.simulate_mouse_up(at, MouseButton::Left, Default::default());
            ResizableLayoutChangeReason::Drag
        } else {
            ResizableLayoutChangeReason::Resize
        };
        redraw(cx);
        assert_eq!(*events.borrow(), [(vec![50., 50.], reason)]);
        assert_eq!(controller.get_layout(), Some(vec![20., 80.]));
    }
}

#[gpui::test]
fn zero_size_collapsed_pane_leaves_tab_order_until_expanded(app: &mut TestAppContext) {
    struct Pane {
        controller: ResizableController,
        action: gpui::FocusHandle,
    }
    impl Render for Pane {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Resizable::with_options(ResizableOptions {
                controller: Some(self.controller.clone()),
                ..Default::default()
            })
            .flex()
            .w(px(208.))
            .h(px(60.))
            .child(
                ResizablePanel::with_props(ResizablePanelProps {
                    id: "tools".into(),
                    collapsible: true,
                    min_size: Some(20.0.into()),
                    ..Default::default()
                })
                .child(
                    div()
                        .id("action")
                        .track_focus(&self.action)
                        .role(Role::Button)
                        .aria_label("Pane action")
                        .size(px(20.)),
                ),
            )
            .child(
                ResizableHandle::new()
                    .w(px(8.))
                    .h_full()
                    .aria_label("Resize tools"),
            )
            .child(ResizablePanel::new("editor"))
        }
    }
    let controller = create_resizable_controller();
    let (view, cx) = app.add_window_view(|_, cx| Pane {
        controller: controller.clone(),
        action: cx.focus_handle().tab_stop(true),
    });
    cx.simulate_accessibility_activation();
    redraw(cx);
    let action = view.read_with(cx, |view, _| view.action.clone());
    let handle = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
        .focus()
        .clone();
    for collapsed in [false, true, false] {
        cx.update(|_, cx| {
            if collapsed {
                assert!(controller.collapse(0, Default::default(), cx));
            } else if controller.is_collapsed("tools") {
                assert!(controller.expand(0, Default::default(), cx));
            }
        });
        redraw(cx);
        cx.update(|window, cx| {
            handle.focus(window, cx);
            window.focus_next(cx);
            assert_eq!(action.is_focused(window), !collapsed);
        });
    }
}

#[gpui::test]
fn second_press_can_drag_and_only_an_unmoved_double_click_resets(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    let (_, cx) = app.add_window_view(|_, _| {
        View(ResizableOptions {
            controller: Some(controller.clone()),
            on_layout_commit: Some(Rc::new(move |sizes, details| {
                log.borrow_mut().push((sizes.to_vec(), details.reason))
            })),
            ..Default::default()
        })
    });
    redraw(cx);
    for offset in [20., 0.] {
        let start = controller.0.instance().unwrap().ctx.parts().all("handle")[0]
            .bounds()
            .unwrap()
            .center();
        let end = start + gpui::point(px(offset), px(0.));
        cx.simulate_event(gpui::MouseDownEvent {
            position: start,
            button: MouseButton::Left,
            modifiers: Default::default(),
            click_count: 2,
            first_mouse: false,
        });
        assert_eq!(calls.borrow().len(), usize::from(offset == 0.));
        if offset != 0. {
            cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        }
        cx.simulate_event(gpui::MouseUpEvent {
            position: end,
            button: MouseButton::Left,
            modifiers: Default::default(),
            click_count: 2,
        });
        redraw(cx);
    }
    assert_eq!(
        *calls.borrow(),
        [
            (vec![60., 40.], ResizableLayoutChangeReason::Drag),
            (vec![50., 50.], ResizableLayoutChangeReason::HandleReset)
        ]
    );
}
