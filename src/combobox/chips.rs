use super::*;
use gpui::{AnyElement, px};
use std::collections::HashMap;

type OverflowRender = dyn Fn(ComboboxChipsOverflowState) -> Div;

/// Native layout options for collapsing chip rows.
#[derive(Clone)]
pub struct ComboboxChipsOverflowProps {
    /// Width to leave for the editable input.
    pub reserve: Pixels,
    /// Gap between chips and the other children of the row.
    pub gap: Pixels,
    /// Draws the number of hidden chips.
    pub render: Rc<OverflowRender>,
}

impl fmt::Debug for ComboboxChipsOverflowProps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ComboboxChipsOverflowProps")
            .field("reserve", &self.reserve)
            .field("gap", &self.gap)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
pub(super) struct ChipMeasurements {
    widths: RefCell<HashMap<SharedString, Pixels>>,
    overflow: Cell<Pixels>,
}

impl ChipMeasurements {
    fn width(&self, key: &str) -> Option<Pixels> {
        self.widths.borrow().get(key).copied()
    }

    fn chip(
        self: &Rc<Self>,
        key: SharedString,
        label: SharedString,
        focus: &FocusHandle,
        child: Div,
    ) -> AnyElement {
        let measurements = self.clone();
        let measured_key = key.clone();
        // GPUI ignores refresh during prepaint. Schedule another layout
        // when a measurement changes the prefix that fits.
        let observer = canvas(
            move |bounds, window, _| {
                let width = bounds.size.width;
                let previous = measurements.widths.borrow().get(&measured_key).copied();
                if width > px(0.) && previous != Some(width) {
                    measurements.widths.borrow_mut().insert(measured_key, width);
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        child
            .id(key)
            .track_focus(focus)
            .tab_stop(false)
            .role(Role::Group)
            .aria_label(label)
            .relative()
            .child(observer)
            .into_any_element()
    }

    fn overflow(self: &Rc<Self>, element: Div) -> AnyElement {
        let measurements = self.clone();
        let observer = canvas(
            move |bounds, window, _| {
                let width = bounds.size.width;
                if width > px(0.) && measurements.overflow.replace(width) != width {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        element
            .id("combobox-chips-overflow")
            .relative()
            .child(observer)
            .into_any_element()
    }
}

// Each known prefix includes the gap before the input. Unknown chips mount
// one at a time when their known prefix fits, so native layout can measure them.
fn chips_that_fit(
    available: Pixels,
    gap: Pixels,
    widths: &[Option<Pixels>],
    overflow: Pixels,
    reserve: Pixels,
) -> usize {
    let fits = |count, used, extra| {
        (if count > 0 { used + gap } else { px(0.) }) + extra + reserve <= available
    };
    let known = widths.iter().take_while(|width| width.is_some()).count();
    let mut used = px(0.);
    let mut shown = 0;
    for (index, width) in widths.iter().take(known).enumerate() {
        used += if index > 0 { gap } else { px(0.) } + width.unwrap_or_default();
        if shown == index && fits(index + 1, used, overflow + gap) {
            shown = index + 1;
        }
    }
    if known == widths.len() {
        if fits(known, used, px(0.)) {
            known
        } else {
            shown
        }
    } else if shown == known {
        shown + 1
    } else {
        shown
    }
}

impl ComboboxApi {
    pub(super) fn chip_elements(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(render) = &self.parts.chip else {
            return Vec::new();
        };
        let ComboboxSelection::Multiple(values) = &self.selected else {
            return Vec::new();
        };
        let keys = values
            .iter()
            .map(|value| self.options.control.to_key(value))
            .collect::<Vec<_>>();
        let shown = self
            .parts
            .chips_overflow
            .as_ref()
            .map_or(values.len(), |options| {
                let widths = keys
                    .iter()
                    .map(|key| self.chip_measurements.width(key))
                    .collect::<Vec<_>>();
                chips_that_fit(
                    self.bounds.get().size.width,
                    options.gap,
                    &widths,
                    self.chip_measurements.overflow.get(),
                    options.reserve,
                )
            });
        self.chip_focus
            .borrow_mut()
            .retain(|key, _| keys.contains(key));
        let mut chips: Vec<_> = values
            .iter()
            .zip(keys)
            .take(shown)
            .map(|(value, key)| {
                let state = ComboboxChip::state(
                    self,
                    ComboboxChipProps {
                        value: value.clone(),
                    },
                );
                let weak = cx.weak_entity();
                let value = value.clone();
                let remove = ComboboxChipRemove {
                    disabled: state.disabled,
                    remove: Rc::new(move |event, window, cx| {
                        _ = weak.update(cx, |combo, cx| {
                            combo.remove_chip(&value, event, cx);
                            combo.focus(window, cx);
                        });
                    }),
                };
                let label = state.label.clone();
                let child = render(state, remove);
                let focus = self
                    .chip_focus
                    .borrow_mut()
                    .entry(key.clone())
                    .or_insert_with(|| cx.focus_handle())
                    .clone();
                if self.parts.chips_overflow.is_some() {
                    self.chip_measurements.chip(key, label, &focus, child)
                } else {
                    child
                        .id(key)
                        .track_focus(&focus)
                        .tab_stop(false)
                        .role(Role::Group)
                        .aria_label(label)
                        .into_any_element()
                }
            })
            .collect();
        if let Some(options) = &self.parts.chips_overflow
            && shown < values.len()
        {
            let overflow = ComboboxChipsOverflow::state(self, shown);
            chips.push(self.chip_measurements.overflow((options.render)(overflow)));
        }
        chips
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "combobox")))]
mod tests {
    use super::*;

    fn fit(widths: &[Option<f32>]) -> usize {
        let widths: Vec<_> = widths.iter().map(|width| width.map(px)).collect();
        chips_that_fit(px(300.), px(4.), &widths, px(40.), px(60.))
    }

    #[test]
    fn reserves_the_overflow_width_only_when_some_chips_do_not_fit() {
        assert_eq!(fit(&[Some(70.), Some(70.), Some(80.)]), 3);
        assert_eq!(fit(&[Some(70.), Some(70.), Some(80.), Some(60.)]), 2);
        assert_eq!(fit(&[Some(250.), Some(20.)]), 0);
        let widths = [Some(px(30.)), Some(px(30.)), Some(px(30.))];
        assert_eq!(
            chips_that_fit(px(110.), px(4.), &widths, px(24.), px(8.)),
            3
        );
        assert_eq!(
            chips_that_fit(px(100.), px(4.), &widths, px(24.), px(8.)),
            1
        );
    }

    #[test]
    fn mounts_one_unmeasured_chip_after_a_prefix_that_fits() {
        assert_eq!(fit(&[Some(70.), None]), 2);
        assert_eq!(fit(&[Some(70.), Some(70.), Some(80.), None]), 2);
        let widths = [Some(px(30.)), None, None];
        assert_eq!(
            chips_that_fit(px(100.), px(4.), &widths, px(24.), px(8.)),
            2
        );
    }
}
