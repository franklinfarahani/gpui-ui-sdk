use super::*;
use gpui::{Modifiers, MouseButton, point, prelude::*, px};
use gpui_ui_sdk::{
    kernel::ChangeSource,
    page::{HistoryEntry, HistoryOptions, create_agent, create_history},
    slider::{SliderControl, SliderThumb, SliderTrack},
};

fn transitions(entries: &[HistoryEntry]) -> Vec<(f64, f64, ChangeSource)> {
    entries
        .iter()
        .map(|entry| {
            assert_eq!(entry.key, "value");
            (
                entry.previous.as_f64().unwrap(),
                entry.value.as_f64().unwrap(),
                entry.source,
            )
        })
        .collect()
}

#[gpui::test]
fn page_history_records_slider_drag_as_one_commit_or_each_live_step(app: &mut TestAppContext) {
    let (slider, cx) = app.add_window_view(|_, cx| {
        SliderBinding::new(
            "Volume",
            SliderOptions {
                min: 0.,
                max: 100.,
                step: 1.,
                default_value: Some(0.0.into()),
                ..Default::default()
            },
            |slider| {
                slider.child(
                    SliderControl::new().w(px(200.)).h_8().child(
                        SliderTrack::new()
                            .w_full()
                            .h_full()
                            .relative()
                            .child(SliderThumb::new().size_4()),
                    ),
                )
            },
            cx,
        )
    });
    cx.run_until_parked();
    let (_agent, committed, live) = cx.update(|_, cx| {
        let agent = create_agent(Default::default(), cx);
        agent.entity().update(cx, |a, cx| {
            a.track(&slider, Access::Interactive, cx);
        });
        let committed = create_history(&agent, HistoryOptions::default(), cx);
        let live = create_history(
            &agent,
            HistoryOptions {
                coalesce: false,
                ..Default::default()
            },
            cx,
        );
        (agent, committed, live)
    });
    let track = cx.debug_bounds("slider-track").unwrap();
    let at = |fraction| point(track.left() + track.size.width * fraction, track.center().y);

    cx.simulate_mouse_down(at(0.2), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(0.4), MouseButton::Left, Modifiers::default());
    committed.read_with(cx, |h, _| assert!(h.entries().is_empty()));
    cx.simulate_mouse_up(at(0.4), MouseButton::Left, Modifiers::default());

    committed.read_with(cx, |h, _| {
        assert_eq!(transitions(h.entries()), [(0., 40., ChangeSource::Mouse)]);
        assert_eq!(h.entries()[0].reason, "drag");
    });
    live.read_with(cx, |h, _| {
        assert_eq!(
            transitions(h.entries()),
            [
                (0., 20., ChangeSource::Mouse),
                (20., 40., ChangeSource::Mouse)
            ],
        );
        assert_eq!(h.entries()[1].reason, "drag");
    });
}
