use super::*;
use crate::kernel::{ChangeSource, with_source};
use gpui::InteractiveElement;
use gpui::{
    Context, Entity, IntoElement, ParentElement, Render, RenderOnce, TestAppContext,
    VisualTestContext, div,
};
const KEYS: [&str; 3] = ["one", "two words", "three"];

#[derive(IntoElement)]
struct Panel(usize, Rc<Cell<[bool; 3]>>);
impl RenderOnce for Panel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut states = self.1.get();
        states[self.0] = true;
        self.1.set(states);
        div().child(KEYS[self.0])
    }
}
struct Example {
    options: TabsOptions,
    disabled: Option<usize>,
    keys: Vec<usize>,
    absent_panel: Option<usize>,
    hidden_until_found: [Option<bool>; 3],
    keep_mounted: Option<usize>,
    panels: Rc<Cell<[bool; 3]>>,
    exit_duration: Duration,
    focus: gpui::FocusHandle,
}
impl Render for Example {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.panels.set([false; 3]);
        Tabs::with_options(self.options.clone())
            .id("example")
            .child(
                TabsList::with_props(()).children(self.keys.iter().map(|&i| {
                    TabsTab::with_props(TabsTabProps {
                        value: KEYS[i].into(),
                        disabled: self.disabled == Some(i),
                    })
                    .child(KEYS[i])
                })),
            )
            .children(
                self.keys
                    .iter()
                    .copied()
                    .filter(|&i| self.absent_panel != Some(i))
                    .map(|i| {
                        TabsPanel::with_props(TabsPanelProps {
                            value: KEYS[i].into(),
                            hidden_until_found: self.hidden_until_found[i],
                            keep_mounted: self.keep_mounted == Some(i),
                            exit_duration: self.exit_duration,
                        })
                        .child(Panel(i, self.panels.clone()))
                        .children((i == 0).then(|| div().id("inside").track_focus(&self.focus)))
                    }),
            )
    }
}
fn mount(
    cx: &mut TestAppContext,
    mut options: TabsOptions,
) -> (TabsController, Entity<Example>, &mut VisualTestContext) {
    let controller = create_tabs_controller();
    options.controller = Some(controller.clone());
    let (view, cx) = cx.add_window_view(|_, cx| Example {
        options,
        keys: vec![0, 1, 2],
        absent_panel: None,
        hidden_until_found: [None; 3],
        keep_mounted: None,
        disabled: None,
        panels: Rc::default(),
        exit_duration: Duration::ZERO,
        focus: cx.focus_handle(),
    });
    crate::testing::settle(cx);
    (controller, view, cx)
}
fn panels(view: &Entity<Example>, cx: &mut VisualTestContext) -> [bool; 3] {
    crate::testing::settle(cx);
    view.read_with(cx, |v, _| v.panels.get())
}
fn owner(view: &Entity<Example>, i: usize, cx: &mut VisualTestContext) {
    view.update(cx, |v, cx| {
        v.options.value = Some(Some(KEYS[i].into()));
        cx.notify();
    });
    crate::testing::settle(cx);
}
fn select(c: &TabsController, i: usize, agent: bool, cx: &mut VisualTestContext) -> bool {
    cx.update(|w, cx| {
        with_source(agent.then_some(ChangeSource::Agent), || {
            c.select(KEYS[i].into(), Default::default(), w, cx)
        })
    })
}
fn controlled() -> TabsOptions {
    TabsOptions {
        value: Some(Some(KEYS[0].into())),
        ..Default::default()
    }
}
#[gpui::test]
fn only_selected_and_explicitly_kept_tab_panels_mount(cx: &mut TestAppContext) {
    let (controller, view, cx) = mount(
        cx,
        TabsOptions {
            default_value: Some(Some(KEYS[0].into())),
            ..Default::default()
        },
    );
    assert_eq!(panels(&view, cx), [true, false, false]);
    view.update(cx, |view, cx| {
        view.keep_mounted = Some(1);
        cx.notify();
    });
    assert_eq!(panels(&view, cx), [true, true, false]);
    assert_eq!(controller.get_value().as_deref(), Some(KEYS[0]));
}

#[gpui::test]
fn controlled_agent_panels_stay_mounted_until_the_owner_leaves_them(cx: &mut TestAppContext) {
    let (c, v, cx) = mount(cx, controlled());
    assert!(select(&c, 1, true, cx));
    assert_eq!(panels(&v, cx), [true, false, false]);
    owner(&v, 1, cx);
    assert_eq!(panels(&v, cx), [true, true, false]);
    owner(&v, 0, cx);
    owner(&v, 1, cx);
    assert_eq!(panels(&v, cx), [false, true, false]);
}
#[gpui::test]
fn controlled_agent_return_keeps_the_panel_it_leaves(cx: &mut TestAppContext) {
    let (c, v, cx) = mount(cx, controlled());
    for (i, agent) in [(1, true), (2, false), (0, true)] {
        assert!(select(&c, i, agent, cx));
        owner(&v, i, cx);
    }
    assert_eq!(panels(&v, cx), [true, false, true]);
}
#[gpui::test]
fn agent_tab_moves_keep_human_panels_until_the_human_leaves(cx: &mut TestAppContext) {
    let (c, v, cx) = mount(cx, Default::default());
    for (i, agent, expected) in [
        (1, true, [true, true, false]),
        (2, true, [true, false, true]),
        (0, true, [true, false, false]),
        (1, true, [true, true, false]),
        (0, false, [true, false, false]),
        (2, false, [false, false, true]),
        (1, true, [false, true, true]),
        // Reselecting the current tab is a no-op. The agent still owns it.
        (1, false, [false, true, true]),
        (0, true, [true, false, true]),
    ] {
        let changes = c.get_value().as_deref() != Some(KEYS[i]);
        assert_eq!(select(&c, i, agent, cx), changes);
        assert_eq!(panels(&v, cx), expected);
    }
}
#[gpui::test]
fn tabs_default_selects_the_tab_and_its_panel_on_first_render(cx: &mut TestAppContext) {
    let (c, v, cx) = mount(
        cx,
        TabsOptions {
            default_value: Some(Some(KEYS[1].into())),
            ..Default::default()
        },
    );
    assert_eq!(panels(&v, cx), [false, true, false]);
    assert_eq!(c.get_value().as_deref(), Some(KEYS[1]));
    cx.update(|w, cx| {
        c.focus(w, cx);
        assert_eq!(c.focused_value(w).as_deref(), Some(KEYS[1]));
    });
}
#[gpui::test]
fn tabs_can_be_selected_imperatively_from_outside_the_view(cx: &mut TestAppContext) {
    let (c, v, cx) = mount(cx, Default::default());
    assert!(select(&c, 2, false, cx));
    assert_eq!(panels(&v, cx), [false, false, true]);
    assert_eq!(
        c.0.instance().unwrap().direction.get(),
        TabsDirection::Right
    );
    assert!(select(&c, 0, false, cx));
    assert_eq!(c.0.instance().unwrap().direction.get(), TabsDirection::Left);
}
#[gpui::test]
fn tabs_focus_disabled_without_selecting_and_wrap(cx: &mut TestAppContext) {
    let (c, v, cx) = mount(cx, Default::default());
    v.update(cx, |v, cx| {
        v.disabled = Some(1);
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.update(|w, cx| c.focus(w, cx));
    cx.simulate_keystrokes("right");
    cx.update(|w, _| assert_eq!(c.focused_value(w).as_deref(), Some(KEYS[1])));
    assert_eq!(c.get_value().as_deref(), Some(KEYS[0]));
    for (key, i) in [
        ("right", 2),
        ("right", 0),
        ("left", 2),
        ("home", 0),
        ("end", 2),
    ] {
        cx.simulate_keystrokes(key);
        assert_eq!(c.get_value().as_deref(), Some(KEYS[i]));
    }
    v.update(cx, |v, cx| {
        v.options.r#loop = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.simulate_keystrokes("right");
    assert_eq!(c.get_value().as_deref(), Some(KEYS[2]));
}
#[gpui::test]
fn manual_rtl_tabs_require_activation(cx: &mut TestAppContext) {
    let (c, _, cx) = mount(
        cx,
        TabsOptions {
            rtl: true,
            activation: TabsActivation::Manual,
            ..Default::default()
        },
    );
    cx.update(|w, cx| c.focus(w, cx));
    cx.simulate_keystrokes("left");
    cx.update(|w, _| assert_eq!(c.focused_value(w).as_deref(), Some(KEYS[1])));
    assert_eq!(c.get_value().as_deref(), Some(KEYS[0]));
    crate::testing::settle(cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    assert_eq!(c.get_value().as_deref(), Some(KEYS[1]));
    assert_eq!(c.0.instance().unwrap().direction.get(), TabsDirection::Left);
}
#[gpui::test]
fn controlled_tabs_request_once_and_wait_for_the_owner(cx: &mut TestAppContext) {
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let (c, v, cx) = mount(
        cx,
        TabsOptions {
            on_value_change: Some(Rc::new(move |_, _, _, _| count.set(count.get() + 1))),
            ..controlled()
        },
    );
    assert!(select(&c, 1, false, cx));
    assert_eq!(c.get_value().as_deref(), Some(KEYS[0]));
    owner(&v, 1, cx);
    assert_eq!(c.get_value().as_deref(), Some(KEYS[1]));
    assert_eq!(calls.get(), 1);
}
#[gpui::test]
fn tabs_navigation_callback_reports_reason_and_can_veto(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let observed = calls.clone();
    let (c, _, cx) = mount(
        cx,
        TabsOptions {
            on_value_change: Some(Rc::new(move |value, d, _, _| {
                observed
                    .borrow_mut()
                    .push((value.clone(), d.interaction.reason));
                d.cancel();
            })),
            ..Default::default()
        },
    );
    cx.update(|w, cx| c.focus(w, cx));
    cx.simulate_keystrokes("right");
    assert!(!select(&c, 2, false, cx));
    assert_eq!(c.get_value().as_deref(), Some(KEYS[0]));
    assert_eq!(
        &*calls.borrow(),
        &[
            (Some(KEYS[1].into()), TabsValueChangeReason::ListNavigation),
            (Some(KEYS[2].into()), TabsValueChangeReason::Imperative)
        ]
    );
}
#[gpui::test]
fn tabs_controller_rejects_disabled_tabs_before_mount(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, define_primitive};
    let (_, _, cx) = mount(cx, Default::default());
    cx.update(|w, cx| {
        let api = define_primitive::<TabsApi>().create(
            "tabs",
            TabsOptions {
                default_value: Some(Some(KEYS[0].into())),
                ..Default::default()
            },
        );
        let _tab = api
            .part::<_, TabsTabState>(
                "tab",
                BaseSlotProps::default(),
                Rc::new(TabsTabProps {
                    value: KEYS[1].into(),
                    disabled: true,
                }),
                cx,
            )
            .unwrap();
        assert!(!api.select(KEYS[1].into(), interaction(Default::default()), w, cx));
        assert_eq!(api.get_value().as_deref(), Some(KEYS[0]));
    });
}
#[gpui::test]
fn vertical_tabs_keep_their_panel_associations_across_reordering(cx: &mut TestAppContext) {
    let (c, v, cx) = mount(
        cx,
        TabsOptions {
            rtl: true,
            ..Default::default()
        },
    );
    v.update(cx, |v, cx| {
        v.keys = vec![0, 2, 1];
        v.options.orientation = TabsOrientation::Vertical;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.update(|w, cx| c.focus(w, cx));
    cx.simulate_keystrokes("down");
    assert_eq!(panels(&v, cx), [false, false, true]);
    assert_eq!(c.get_value().as_deref(), Some(KEYS[2]));
    assert_eq!(c.0.instance().unwrap().direction.get(), TabsDirection::Down);
    cx.simulate_keystrokes("up");
    assert_eq!(c.0.instance().unwrap().direction.get(), TabsDirection::Up);
}
#[gpui::test]
fn replacing_tabs_preserves_focus_in_retained_panel(cx: &mut TestAppContext) {
    let (_, v, cx) = mount(cx, Default::default());
    let focus = v.read_with(cx, |v, _| v.focus.clone());
    cx.update(|w, cx| focus.focus(w, cx));
    v.update(cx, |v, cx| {
        v.keys = vec![2, 0];
        cx.notify();
    });
    assert_eq!(panels(&v, cx), [true, false, false]);
    cx.update(|w, _| assert!(focus.is_focused(w)));
}
#[gpui::test]
fn restoration_and_removal_preserve_their_change_reasons(cx: &mut TestAppContext) {
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let captured = reasons.clone();
    let (c, v, cx) = mount(
        cx,
        TabsOptions {
            on_value_change: Some(Rc::new(move |_, d, _, _| {
                captured.borrow_mut().push(d.interaction.reason)
            })),
            ..Default::default()
        },
    );
    select(&c, 2, false, cx);
    v.update(cx, |v, cx| {
        v.keys = vec![0, 1];
        cx.notify();
    });
    assert_eq!(panels(&v, cx), [true, false, false]);
    assert_eq!(
        &*reasons.borrow(),
        &[
            TabsValueChangeReason::Imperative,
            TabsValueChangeReason::ItemRemoved
        ]
    );
}

#[gpui::test]
fn agent_panel_is_present_during_the_change_and_veto_keeps_nothing(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, present, subscribe};
    let (c, _, cx) = mount(
        cx,
        TabsOptions {
            on_value_change: Some(Rc::new(|next, d, _, _| {
                if next.as_deref() == Some(KEYS[2]) {
                    d.cancel();
                }
            })),
            ..Default::default()
        },
    );
    let api = c.0.instance().unwrap();
    let panel = cx.update(|_, cx| {
        Rc::new(
            api.part::<_, TabsPanelState>(
                "panel",
                BaseSlotProps::default(),
                Rc::new(TabsPanelProps {
                    value: KEYS[0].into(),
                    keep_mounted: false,
                    ..Default::default()
                }),
                cx,
            )
            .unwrap(),
        )
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    let subscription = subscribe(&panel, {
        let seen = seen.clone();
        let panel = panel.clone();
        move |_| seen.borrow_mut().push(present(&panel))
    });
    assert!(!select(&c, 2, true, cx));
    assert!(api.retained.borrow().is_empty());
    assert!(select(&c, 1, true, cx));
    assert!(!seen.borrow().is_empty());
    assert!(seen.borrow().iter().all(|p| *p));
    assert!(present(&panel));
    drop(subscription);
}

struct IndicatorExample {
    options: TabsOptions,
    keys: Vec<usize>,
    hidden: bool,
    widths: [f32; 3],
    samples: Rc<RefCell<Vec<TabsIndicatorState>>>,
}

impl Render for IndicatorExample {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui::{Styled as _, prelude::FluentBuilder as _, px};
        let widths = self.widths;
        let samples = self.samples.clone();
        div().when(self.hidden, |element| element.hidden()).child(
            Tabs::with_options(self.options.clone())
                .id("indicator-tabs")
                .child(
                    TabsList::with_props(())
                        .flex()
                        .children(self.keys.iter().map(|&i| {
                            TabsTab::with_props(TabsTabProps {
                                value: KEYS[i].into(),
                                disabled: false,
                            })
                            .w(px(widths[i]))
                            .h(px(32.))
                            .child(KEYS[i])
                        }))
                        .child(TabsIndicator::with_props(Default::default()).with_state(
                            move |part, state| {
                                samples.borrow_mut().push(state.clone());
                                part
                            },
                        )),
                ),
        )
    }
}

#[gpui::test]
fn tabs_indicator_publishes_direction_with_the_new_measured_box(cx: &mut TestAppContext) {
    let controller = create_tabs_controller();
    let samples = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|_, _| IndicatorExample {
        options: TabsOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some(KEYS[0].into())),
            ..Default::default()
        },
        keys: vec![0, 1, 2],
        hidden: false,
        widths: [40., 64., 80.],
        samples: samples.clone(),
    });
    crate::testing::settle(cx);
    let initial = samples.borrow().last().unwrap().clone();
    assert_eq!(initial.direction, TabsDirection::None);
    let old = initial.bounds.unwrap();
    samples.borrow_mut().clear();
    assert!(select(&controller, 1, false, cx));
    crate::testing::settle(cx);
    let samples = samples.borrow();
    assert!(!samples.is_empty());
    for state in samples
        .iter()
        .filter(|state| state.bounds.is_some_and(|bounds| bounds != old))
    {
        assert_eq!(state.direction, TabsDirection::Right);
    }
    assert_eq!(
        samples.last().unwrap().bounds.unwrap().size.width,
        gpui::px(64.)
    );
    assert_eq!(samples.last().unwrap().direction, TabsDirection::Right);
}

#[gpui::test]
fn tabs_indicator_tracks_only_mounted_tab_geometry(cx: &mut TestAppContext) {
    let controller = create_tabs_controller();
    let samples = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, _| IndicatorExample {
        options: TabsOptions {
            controller: Some(controller.clone()),
            value: Some(Some(KEYS[2].into())),
            ..Default::default()
        },
        keys: vec![0, 1, 2],
        hidden: false,
        widths: [40., 64., 80.],
        samples: samples.clone(),
    });
    crate::testing::settle(cx);
    let initial = samples.borrow().last().unwrap().bounds.unwrap();
    view.update(cx, |view, cx| {
        view.keys.pop();
        cx.notify();
    });
    crate::testing::settle(cx);
    assert!(samples.borrow().last().unwrap().bounds.is_none());
    view.update(cx, |view, cx| {
        view.keys.push(2);
        view.widths[2] = 96.;
        cx.notify();
    });
    crate::testing::settle(cx);
    let restored = samples.borrow().last().unwrap().bounds.unwrap();
    assert_ne!(initial, restored);
    assert_eq!(restored.size.width, gpui::px(96.));
}

#[gpui::test]
fn tabs_indicator_keeps_the_last_box_while_its_ancestor_is_hidden(cx: &mut TestAppContext) {
    let controller = create_tabs_controller();
    let samples = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, _| IndicatorExample {
        options: TabsOptions {
            controller: Some(controller),
            ..Default::default()
        },
        keys: vec![0, 1, 2],
        hidden: false,
        widths: [40., 64., 80.],
        samples: samples.clone(),
    });
    crate::testing::settle(cx);
    let initial = samples.borrow().last().unwrap().bounds.unwrap();
    view.update(cx, |view, cx| {
        view.hidden = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(samples.borrow().last().unwrap().bounds, Some(initial));
    view.update(cx, |view, cx| {
        view.hidden = false;
        view.widths[0] = 66.;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(
        samples.borrow().last().unwrap().bounds.unwrap().size.width,
        gpui::px(66.)
    );
}

#[gpui::test]
fn tabs_with_an_absent_default_select_the_first_mounted_tab(cx: &mut TestAppContext) {
    let (controller, _, _) = mount(
        cx,
        TabsOptions {
            default_value: Some(Some("not-mounted".into())),
            ..Default::default()
        },
    );
    assert_eq!(controller.get_value().as_deref(), Some(KEYS[0]));
}

#[gpui::test]
fn app_search_reveals_a_retained_tab_and_respects_controlled_refusal(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let captured = changes.clone();
    let refuse = Rc::new(Cell::new(true));
    let veto = refuse.clone();
    let (controller, view, cx) = mount(
        cx,
        TabsOptions {
            hidden_until_found: true,
            on_value_change: Some(Rc::new(move |next, details, _, _| {
                captured.borrow_mut().push((next.clone(), details.reason));
                if veto.get() {
                    details.cancel();
                }
            })),
            ..controlled()
        },
    );
    cx.simulate_accessibility_activation();
    let shown = |cx: &mut VisualTestContext| {
        crate::testing::settle(cx);
        let json = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .filter(|node| node["aria"]["role"] == "TabPanel")
            .count()
    };
    assert_eq!(panels(&view, cx), [true; 3]);
    assert_eq!(shown(cx), 1);
    view.update(cx, |view, cx| {
        view.hidden_until_found[2] = Some(false);
        cx.notify();
    });
    assert_eq!(panels(&view, cx), [true, true, false]);
    let reveal = |cx: &mut VisualTestContext| {
        cx.update(|w, cx| {
            controller.select(
                KEYS[1].into(),
                TabsChangeOptions {
                    reason: Some(TabsValueChangeReason::FindInPage),
                    event: None,
                },
                w,
                cx,
            )
        })
    };
    assert!(!reveal(cx));
    assert_eq!(controller.get_value().as_deref(), Some(KEYS[0]));
    refuse.set(false);
    assert!(reveal(cx));
    assert_eq!(controller.get_value().as_deref(), Some(KEYS[0]));
    owner(&view, 1, cx);
    assert_eq!(controller.get_value().as_deref(), Some(KEYS[1]));
    assert_eq!(shown(cx), 1);
    assert_eq!(
        *changes.borrow(),
        [
            (Some(KEYS[1].into()), TabsValueChangeReason::FindInPage),
            (Some(KEYS[1].into()), TabsValueChangeReason::FindInPage),
        ]
    );
    view.update(cx, |view, cx| {
        view.options.hidden_until_found = false;
        view.hidden_until_found[0] = Some(true);
        cx.notify();
    });
    assert_eq!(panels(&view, cx), [true, true, false]);
    assert_eq!(shown(cx), 1);
    view.update(cx, |view, cx| {
        view.hidden_until_found[0] = None;
        cx.notify();
    });
    assert_eq!(panels(&view, cx), [false, true, false]);
}

#[gpui::test]
fn synchronous_agent_echo_retains_the_users_panel(cx: &mut TestAppContext) {
    let (controller, view, cx) = mount(cx, controlled());
    let api = controller.0.instance().unwrap();
    let owner = view.downgrade();
    let echo = controller.clone();
    api.set_options(TabsOptions {
        on_value_change: Some(Rc::new(move |next, _, _, cx| {
            owner
                .update(cx, |view, _| view.options.value = Some(next.clone()))
                .unwrap();
            let api = echo.0.instance().unwrap();
            api.set_options(TabsOptions {
                value: Some(next.clone()),
                ..(*api.options()).clone()
            });
        })),
        ..(*api.options()).clone()
    });
    assert!(select(&controller, 1, true, cx));
    assert_eq!(controller.get_value().as_deref(), Some(KEYS[1]));
    assert_eq!(panels(&view, cx), [true, true, false]);
}

#[gpui::test]
fn reentrant_controlled_selection_uses_the_applied_value_for_panel_metadata(
    cx: &mut TestAppContext,
) {
    let callback_controller = Rc::new(RefCell::new(None::<TabsController>));
    let captured = callback_controller.clone();
    let (controller, view, cx) = mount(
        cx,
        TabsOptions {
            value: Some(Some(KEYS[1].into())),
            on_value_change: Some(Rc::new(move |next, _, window, cx| {
                if next.as_deref() == Some(KEYS[0]) {
                    let controller = captured.borrow().as_ref().unwrap().clone();
                    assert!(with_source(None, || controller.select(
                        KEYS[2].into(),
                        TabsChangeOptions {
                            reason: Some(TabsValueChangeReason::FindInPage),
                            event: None,
                        },
                        window,
                        cx,
                    )));
                }
            })),
            ..Default::default()
        },
    );
    callback_controller.replace(Some(controller.clone()));
    let api = controller.0.instance().unwrap();
    assert!(select(&controller, 0, true, cx));
    assert_eq!(controller.get_value().as_deref(), Some(KEYS[1]));
    assert_eq!(api.direction.get(), TabsDirection::None);
    owner(&view, 2, cx);
    assert_eq!(api.direction.get(), TabsDirection::Right);
    assert_eq!(panels(&view, cx), [false, false, true]);
    owner(&view, 1, cx);
    assert_eq!(api.direction.get(), TabsDirection::Left);
}

#[gpui::test]
fn outgoing_panels_survive_until_their_exit_finishes_and_can_be_reselected(
    cx: &mut TestAppContext,
) {
    let (controller, view, cx) = mount(cx, TabsOptions::default());
    view.update(cx, |view, cx| {
        view.exit_duration = Duration::from_millis(120);
        cx.notify();
    });
    assert_eq!(panels(&view, cx), [true, false, false]);
    assert!(select(&controller, 1, false, cx));
    assert_eq!(panels(&view, cx), [true, true, false]);
    cx.executor().advance_clock(Duration::from_millis(80));
    assert!(select(&controller, 0, false, cx));
    assert_eq!(panels(&view, cx), [true, true, false]);
    cx.executor().advance_clock(Duration::from_millis(50));
    assert_eq!(panels(&view, cx), [true, true, false]);
    cx.executor().advance_clock(Duration::from_millis(80));
    assert_eq!(panels(&view, cx), [true, false, false]);
}

#[gpui::test]
fn tabs_reveal_selection_by_only_the_clipped_distance(cx: &mut TestAppContext) {
    use gpui::{StatefulInteractiveElement as _, Styled as _};

    struct ScrollingTabs(TabsOptions);

    impl Render for ScrollingTabs {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Tabs::with_options(self.0.clone())
                .id("scrolling-tabs")
                .child(
                    TabsList::with_props(())
                        .w(px(300.))
                        .overflow_x_scroll()
                        .flex()
                        .children(
                            [
                                ("start", 100.),
                                ("visible", 80.),
                                ("middle", 100.),
                                ("clipped", 80.),
                                ("tail", 200.),
                            ]
                            .map(|(value, width)| {
                                TabsTab::with_props(TabsTabProps {
                                    value: value.into(),
                                    disabled: false,
                                })
                                .w(px(width))
                                .h(px(32.))
                                .flex_none()
                                .child(value)
                            }),
                        ),
                )
        }
    }

    let controller = create_tabs_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        ScrollingTabs(TabsOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some("visible".into())),
            ..Default::default()
        })
    });
    crate::testing::settle(cx);
    let api = controller.0.instance().unwrap();
    let list = api.context.parts().first("list").unwrap();
    let scroll = list.scroll();
    assert_eq!(scroll.offset().x, px(0.));
    cx.update(|window, cx| {
        assert!(controller.select("clipped".into(), Default::default(), window, cx))
    });
    crate::testing::settle(cx);
    assert_eq!(scroll.offset().x, px(-60.));

    cx.update(|window, _| {
        scroll.set_offset(point(px(-200.), px(0.)));
        window.refresh();
    });
    crate::testing::settle(cx);
    assert_eq!(scroll.offset().x, px(-200.));
    cx.update(|window, cx| {
        assert!(controller.select("visible".into(), Default::default(), window, cx))
    });
    crate::testing::settle(cx);
    assert_eq!(scroll.offset().x, px(-100.));
}

#[gpui::test]
fn tabs_panel_observers_see_the_new_value_and_outgoing_exit_together(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, part_state, subscribe};

    let (controller, view, cx) = mount(cx, Default::default());
    let exit_duration = Duration::from_millis(120);
    view.update(cx, |view, cx| {
        view.exit_duration = exit_duration;
        cx.notify();
    });
    crate::testing::settle(cx);
    let api = controller.0.instance().unwrap();
    let [outgoing, incoming] = cx.update(|_, cx| {
        [KEYS[0], KEYS[1]].map(|value| {
            Rc::new(
                api.part::<TabsPanelProps, TabsPanelState>(
                    "panel",
                    BaseSlotProps::default(),
                    Rc::new(TabsPanelProps {
                        value: value.into(),
                        exit_duration,
                        ..Default::default()
                    }),
                    cx,
                )
                .unwrap(),
            )
        })
    });
    let samples = Rc::new(RefCell::new(Vec::new()));
    let _subscriptions = [outgoing, incoming].map(|panel| {
        let samples = samples.clone();
        let observed = panel.clone();
        let api = api.clone();
        subscribe(&panel, move |_| {
            let state = api.get();
            let key = observed.key();
            let panel = part_state(&observed);
            assert_eq!(panel.exiting, state.exiting.contains_key(key));
            assert_eq!(panel.selected, state.value.as_ref() == Some(key));
            let exiting = state.exiting.keys().cloned().collect::<Vec<_>>();
            samples
                .borrow_mut()
                .push((key.clone(), state.value, exiting));
        })
    });

    assert!(select(&controller, 1, false, cx));
    assert_eq!(
        &*samples.borrow(),
        &[KEYS[0], KEYS[0], KEYS[1]]
            .map(|key| { (key.into(), Some(KEYS[1].into()), vec![KEYS[0].into()]) })
    );

    // The owner can reverse an exit before the animation finishes. Its
    // delivered write includes the new exit membership in the same pass.
    samples.borrow_mut().clear();
    owner(&view, 0, cx);
    assert_eq!(
        &*samples.borrow(),
        &[KEYS[1], KEYS[0]].map(|key| { (key.into(), Some(KEYS[0].into()), vec![KEYS[1].into()]) })
    );
}

#[gpui::test]
fn tabs_subscriptions_only_hear_changed_selection_stop_exit_and_membership(
    cx: &mut TestAppContext,
) {
    use crate::kernel::{BaseSlotProps, subscribe};

    let (controller, view, cx) = mount(cx, Default::default());
    let exit_duration = Duration::from_millis(120);
    view.update(cx, |view, cx| {
        view.exit_duration = exit_duration;
        cx.notify();
    });
    crate::testing::settle(cx);
    let api = controller.0.instance().unwrap();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let record = |name| {
        let heard = heard.clone();
        move |_: &crate::kernel::StoreUpdate<TabsStore, ()>| heard.borrow_mut().push(name)
    };

    let _subscriptions = cx.update(|_, cx| {
        let list = api
            .part::<(), TabsListState>("list", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        let mut subscriptions = vec![subscribe(&list, record("list"))];
        for (key, tab_name, panel_name) in [
            (KEYS[0], "tab 1", "panel 1"),
            (KEYS[1], "tab 2", "panel 2"),
            (KEYS[2], "tab 3", "panel 3"),
        ] {
            let tab = api
                .part::<TabsTabProps, TabsTabState>(
                    "tab",
                    BaseSlotProps::default(),
                    Rc::new(TabsTabProps {
                        value: key.into(),
                        disabled: false,
                    }),
                    cx,
                )
                .unwrap();
            let panel = api
                .part::<TabsPanelProps, TabsPanelState>(
                    "panel",
                    BaseSlotProps::default(),
                    Rc::new(TabsPanelProps {
                        value: key.into(),
                        exit_duration,
                        ..Default::default()
                    }),
                    cx,
                )
                .unwrap();
            subscriptions.extend([
                subscribe(&tab, record(tab_name)),
                subscribe(&panel, record(panel_name)),
            ]);
        }
        subscriptions
    });
    let assert_heard = |expected: &[&str]| {
        let mut sample = heard.take();
        sample.sort_unstable();
        assert_eq!(sample, expected);
    };
    assert!(select(&controller, 1, false, cx));
    // Five distinct parts. The list and outgoing panel hear both writes.
    assert_heard(&[
        "list", "list", "panel 1", "panel 1", "panel 2", "tab 1", "tab 2",
    ]);
    crate::testing::settle(cx);
    cx.executor().advance_clock(exit_duration);
    crate::testing::settle(cx);
    assert_heard(&["list", "panel 1"]);

    view.update(cx, |view, cx| {
        view.absent_panel = Some(2);
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_heard(&["list", "tab 3"]);

    view.update(cx, |view, cx| {
        view.disabled = Some(1);
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_heard(&["list", "tab 1", "tab 2"]);

    cx.update(|window, cx| {
        assert!(!controller.set_value(Some(KEYS[1].into()), Default::default(), window, cx));
    });
    assert_heard(&[]);

    cx.update(|window, cx| {
        assert!(controller.set_value(Some("gone".into()), Default::default(), window, cx));
    });
    assert_heard(&["list", "list", "panel 2", "panel 2", "tab 2"]);
    cx.update(|window, cx| {
        assert!(controller.set_value(None, Default::default(), window, cx));
    });
    assert_heard(&["list"]);
    assert_eq!(controller.get_value(), None);

    cx.update(|window, cx| {
        controller.focus(window, cx);
        assert_eq!(controller.focused_value(window).as_deref(), Some(KEYS[0]));
    });
}

#[gpui::test]
fn selected_panel_takes_the_tab_stop_only_without_a_tabbable_child(cx: &mut TestAppContext) {
    use gpui::{AppContext as _, Styled as _, px};

    #[derive(Clone, Copy, Debug)]
    enum Content {
        Text,
        Enabled,
        Disabled,
        SingleLine,
        Multiline,
        Cached,
    }

    struct CachedAction(Rc<Cell<usize>>);
    impl Render for CachedAction {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let calls = self.0.clone();
            crate::button::Button::new()
                .aria_label("Save")
                .child("Save")
                .on_click(move |_, _, _| calls.set(calls.get() + 1))
        }
    }

    struct PanelTraversal(Content, Entity<CachedAction>);

    impl Render for PanelTraversal {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let content = match self.0 {
                Content::Cached => gpui::AnyView::from(self.1.clone())
                    .cached(gpui::StyleRefinement::default().w(px(120.)).h(px(30.)))
                    .into_any_element(),
                Content::Text => "Panel information".into_any_element(),
                Content::Enabled | Content::Disabled => crate::field::FieldSet::new()
                    .disabled(matches!(self.0, Content::Disabled))
                    .child(
                        crate::button::Button::new()
                            .aria_label("Edit details")
                            .child("Edit details"),
                    )
                    .into_any_element(),
                Content::SingleLine => crate::input::Input::new()
                    .aria_label("Title")
                    .into_any_element(),
                Content::Multiline => crate::input::Textarea::new()
                    .aria_label("Notes")
                    .into_any_element(),
            };
            div()
                .child(
                    Tabs::with_options(TabsOptions {
                        default_value: Some(Some("details".into())),
                        ..Default::default()
                    })
                    .id("panel-traversal")
                    .child(
                        TabsList::with_props(()).child(
                            TabsTab::with_props(TabsTabProps {
                                value: "details".into(),
                                ..Default::default()
                            })
                            .aria_label("Details")
                            .child("Details"),
                        ),
                    )
                    .child(
                        TabsPanel::with_props(TabsPanelProps {
                            value: "details".into(),
                            ..Default::default()
                        })
                        .child(div().child(content)),
                    ),
                )
                .child(
                    crate::button::Button::new()
                        .aria_label("After tabs")
                        .child("After tabs"),
                )
        }
    }

    let saves = Rc::new(Cell::new(0));
    let mut page = crate::testing::mount(cx, |_, cx| {
        PanelTraversal(Content::Text, cx.new(|_| CachedAction(saves.clone())))
    });
    let view = page.root().clone();
    let press = |keys: &str,
                 role: &str,
                 label: Option<&str>,
                 page: &mut crate::testing::Mounted<PanelTraversal>| {
        page.keys(keys);
        // GPUI replays cached tab handles and handlers without rebuilding
        // the debug accessibility node. Verify the actual focused action.
        if label == Some("Save") {
            let before = saves.get();
            page.keys("enter");
            assert_eq!(saves.get(), before + 1, "{keys}");
            return;
        }
        let tree = page.accessibility_tree().unwrap();
        let focus = tree["gpui_focus"].as_str().expect("keyboard focus");
        assert_eq!(tree["nodes"][focus]["aria"]["role"], role, "{keys}");
        if let Some(label) = label {
            assert_eq!(tree["nodes"][focus]["aria"]["label"], label, "{keys}");
        }
    };

    press("tab", "Tab", Some("Details"), &mut page);
    for content in [
        Content::Text,
        Content::Disabled,
        Content::Enabled,
        Content::Disabled,
        Content::SingleLine,
        Content::Multiline,
        Content::Cached,
        Content::Cached,
        Content::Text,
    ] {
        view.update(page.context(), |view, cx| {
            view.0 = content;
            cx.notify();
        });
        page.settle();
        let (role, label) = match content {
            Content::Enabled => ("Button", Some("Edit details")),
            Content::SingleLine => ("TextInput", Some("Title")),
            Content::Multiline => ("MultilineTextInput", Some("Notes")),
            Content::Cached => ("Button", Some("Save")),
            Content::Text | Content::Disabled => ("TabPanel", None),
        };

        press("tab", role, label, &mut page);
        press("tab", "Button", Some("After tabs"), &mut page);
        press("shift-tab", role, label, &mut page);
        press("shift-tab", "Tab", Some("Details"), &mut page);
    }
}
