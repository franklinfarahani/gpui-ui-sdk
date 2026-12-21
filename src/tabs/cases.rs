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
    panels: Rc<Cell<[bool; 3]>>,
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
            .children(self.keys.iter().map(|&i| {
                TabsPanel::with_props(TabsPanelProps {
                    value: KEYS[i].into(),
                    keep_mounted: false,
                })
                .child(Panel(i, self.panels.clone()))
                .children((i == 0).then(|| div().id("inside").track_focus(&self.focus)))
            }))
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
        disabled: None,
        panels: Rc::default(),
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
        (1, false, [false, true, true]),
        (0, true, [true, true, true]),
    ] {
        select(&c, i, agent, cx);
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
