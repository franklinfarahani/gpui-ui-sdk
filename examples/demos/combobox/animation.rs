use super::variant::{framework_options, framework_parts, row};
use crate::shared::{log, styles};
use gpui::{App, RenderOnce, Window, div, prelude::*};
use gpui_ui_sdk::combobox::{Combobox, ComboboxItemIndicator, ComboboxItemIndicatorProps};
use gpui_ui_sdk::motion::{Presence, PresenceMotion, PresencePhase, animate_in, animate_out};
use std::{rc::Rc, time::Duration};

#[derive(IntoElement)]
struct Check {
    selected: bool,
    duration: Duration,
}

impl RenderOnce for Check {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // ComboboxItem scopes this state to the option, including when the list is filtered.
        let presence = window.use_state(cx, |_, _| Presence::new(false));
        let shown = matches!(
            presence.read(cx).phase(),
            PresencePhase::Entering | PresencePhase::Shown
        );
        if shown != self.selected {
            let motion = PresenceMotion {
                duration: self.duration,
                ..Default::default()
            };
            if self.selected {
                animate_in(&presence, motion, None, window, cx);
            } else {
                animate_out(&presence, motion, None, window, cx);
            }
        }
        div()
            .opacity(presence.read(cx).progress(cx))
            .child(styles::check_icon())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut options = framework_options();
        options.on_open_change_complete = Some(Rc::new(|open| {
            log(if open {
                "Finished opening"
            } else {
                "Finished closing"
            });
        }));
        let mut combo = Combobox::new(options, cx);
        let duration = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            Duration::from_millis(150)
        };
        let mut parts = framework_parts();
        parts.content_props.enter_duration = duration;
        parts.content_props.exit_duration = duration;
        parts.item = Rc::new(move |item| {
            row(&item)
                .child(item.label)
                .children(ComboboxItemIndicator::bind(
                    item.selected,
                    ComboboxItemIndicatorProps { keep_mounted: true },
                    |state| {
                        div().child(Check {
                            selected: state.selected,
                            duration,
                        })
                    },
                ))
        });
        combo.set_parts(parts, cx);
        combo
    })
}
