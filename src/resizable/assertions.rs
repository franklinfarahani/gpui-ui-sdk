use super::*;
use gpui::{Context, MouseButton, Render, Styled, TestAppContext, VisualTestContext, prelude::*};
use std::time::Duration;

struct Pair(ResizableOptions);

impl Render for Pair {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Resizable::with_options(self.0.clone())
            .flex()
            .w(px(208.))
            .h(px(60.))
            .child(
                ResizablePanel::new("first")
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
fn controlled_drag_saves_only_the_applied_layout_and_restores_it_on_remount(
    app: &mut TestAppContext,
) {
    let controller = create_resizable_controller();
    let requested = Rc::new(RefCell::new(Vec::new()));
    let proposals = requested.clone();
    let committed = Rc::new(RefCell::new(Vec::new()));
    let commits = committed.clone();
    let writes = Rc::new(RefCell::new(Vec::new()));
    let read = writes.clone();
    let write = writes.clone();
    let expected_key = resizable_storage_key("pending");
    let storage = ResizableStorage::new(
        move |key, _| {
            assert_eq!(key, expected_key);
            read.borrow().last().cloned()
        },
        move |key, json, _| {
            assert_eq!(key, resizable_storage_key("pending"));
            write.borrow_mut().push(json);
            true
        },
    );
    let clock = app.background_executor.clone();
    let (view, cx) = app.add_window_view(|_, _| {
        Pair(ResizableOptions {
            controller: Some(controller.clone()),
            layout: Some(vec![30., 70.]),
            auto_save_id: Some("pending".into()),
            storage: Some(storage.clone()),
            on_layout_change: Some(Rc::new(move |layout, _| {
                proposals.borrow_mut().push(layout.to_vec());
            })),
            on_layout_commit: Some(Rc::new(move |layout, details| {
                commits.borrow_mut().push((layout.to_vec(), details.reason));
            })),
            ..Default::default()
        })
    });
    redraw(cx);
    let change_owner = |layout, cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| {
            view.0.layout = Some(layout);
            cx.notify();
        });
        redraw(cx);
    };
    let drag = |cx: &mut VisualTestContext| {
        let start = cx.update(|window, _| {
            window.activate_window();
            controller.0.instance().unwrap().ctx.parts().all("handle")[0]
                .bounds()
                .unwrap()
                .center()
        });
        let end = start + gpui::point(px(20.), px(0.));
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Default::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    };

    drag(cx);
    assert_eq!(requested.borrow().as_slice(), &[vec![40., 60.]]);
    clock.advance_clock(Duration::from_millis(101));
    cx.run_until_parked();
    change_owner(vec![50., 50.], cx);
    assert!(committed.borrow().is_empty());
    assert!(writes.borrow().is_empty());

    drag(cx);
    assert_eq!(requested.borrow().last(), Some(&vec![60., 40.]));
    assert!(committed.borrow().is_empty());
    assert!(writes.borrow().is_empty());
    change_owner(vec![60., 40.], cx);
    clock.advance_clock(Duration::from_millis(101));
    cx.run_until_parked();
    assert_eq!(
        committed.borrow().as_slice(),
        &[(vec![60., 40.], ResizableLayoutChangeReason::Drag)]
    );
    assert_eq!(writes.borrow().len(), 1);
    assert_eq!(
        serde_json::from_str::<BTreeMap<String, Vec<f32>>>(&writes.borrow()[0]).unwrap(),
        BTreeMap::from([("first,second".into(), vec![60., 40.])])
    );

    let new_controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| {
        Pair(ResizableOptions {
            controller: Some(new_controller.clone()),
            auto_save_id: Some("pending".into()),
            storage: Some(storage),
            ..Default::default()
        })
    });
    redraw(cx);
    assert_eq!(new_controller.get_layout(), Some(vec![60., 40.]));
    assert_eq!(writes.borrow().len(), 1);
}

#[gpui::test]
fn modified_splitter_arrows_leave_layout_unchanged(app: &mut TestAppContext) {
    let controller = create_resizable_controller();
    let (_, cx) = app.add_window_view(|_, _| {
        Pair(ResizableOptions {
            controller: Some(controller.clone()),
            default_layout: Some(vec![30., 70.]),
            ..Default::default()
        })
    });
    redraw(cx);
    cx.update(|window, app| {
        controller.0.instance().unwrap().ctx.parts().all("handle")[0]
            .focus()
            .focus(window, app);
    });
    for key in ["alt-right", "ctrl-right", "cmd-right"] {
        cx.simulate_keystrokes(key);
        assert_eq!(controller.get_layout(), Some(vec![30., 70.]), "{key}");
    }
    cx.simulate_keystrokes("right");
    assert_eq!(controller.get_layout(), Some(vec![31., 69.]));
}

#[test]
fn resizable_mixed_sizes_resolve_against_measured_space() {
    let space = px(800.);
    let rem = px(20.);
    assert_eq!(ResizableSize::Percent(30.).resolve(px(0.), rem), Some(30.));
    assert_eq!(
        ResizableSize::Pixels(px(200.)).resolve(space, rem),
        Some(25.)
    );
    assert_eq!(ResizableSize::Rems(10.).resolve(space, rem), Some(25.));

    let pixel_min = ResizablePanelProps {
        min_size: Some(px(200.).into()),
        ..Default::default()
    };
    assert_eq!(ResizableSize::Pixels(px(200.)).resolve(px(0.), rem), None);
    assert_eq!(Constraints::of(&pixel_min, px(0.), rem).min, 0.);
    assert_eq!(Constraints::of(&pixel_min, space, rem).min, 25.);

    let crossed = Constraints::of(
        &ResizablePanelProps {
            min_size: Some(30.0.into()),
            max_size: Some(px(160.).into()),
            collapsed_size: Some(ResizableSize::Rems(16.)),
            collapsible: true,
            ..Default::default()
        },
        space,
        rem,
    );
    assert_eq!(
        (crossed.min, crossed.max, crossed.collapsed),
        (30., 30., Some(30.))
    );
}

#[gpui::test]
fn a_layout_for_pending_panels_waits_while_the_saved_pair_is_mounted(app: &mut TestAppContext) {
    struct Editor {
        options: ResizableOptions,
        preview: bool,
    }

    impl Render for Editor {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut group = Resizable::with_options(self.options.clone())
                .flex()
                .w(px(308.))
                .h(px(60.))
                .child(ResizablePanel::new("first"))
                .child(ResizableHandle::new().w(px(8.)).h_full())
                .child(ResizablePanel::new("second"));
            if self.preview {
                group = group
                    .child(ResizableHandle::new().w(px(8.)).h_full())
                    .child(ResizablePanel::new("preview"));
            }
            group
        }
    }

    let controller = create_resizable_controller();
    let proposals = Rc::new(Cell::new(0));
    let count = proposals.clone();
    let storage = ResizableStorage::new(
        |_, _| Some(r#"{"first,second":[35,65]}"#.into()),
        |_, _, _| false,
    );
    let (view, cx) = app.add_window_view(|_, _| Editor {
        options: ResizableOptions {
            controller: Some(controller.clone()),
            layout: Some(vec![20., 30., 50.]),
            default_layout: Some(vec![40., 60.]),
            auto_save_id: Some("editor".into()),
            storage: Some(storage),
            on_layout_change: Some(Rc::new(move |_, _| count.set(count.get() + 1))),
            ..Default::default()
        },
        preview: false,
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![35., 65.]));
    view.update(cx, |view, cx| {
        view.preview = true;
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![20., 30., 50.]));
    view.update(cx, |view, cx| {
        view.preview = false;
        cx.notify();
    });
    redraw(cx);
    assert_eq!(controller.get_layout(), Some(vec![35., 65.]));
    assert_eq!(proposals.get(), 0);
}
