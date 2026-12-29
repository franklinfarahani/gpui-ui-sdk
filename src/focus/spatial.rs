use super::RovingFocusMoveContext;
use super::navigation_key;
use crate::kernel::PartHandle;
use crate::navigation::NavigationKey;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "grid")))]
use gpui::{App, FocusHandle, Window};
use gpui::{Bounds, KeyDownEvent, Keystroke, Pixels, SharedString};
use std::rc::Rc;

/// Physical bounds for spatial navigation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialRect {
    /// Left edge.
    pub left: f64,
    /// Top edge.
    pub top: f64,
    /// Right edge.
    pub right: f64,
    /// Bottom edge.
    pub bottom: f64,
}

impl From<Bounds<Pixels>> for SpatialRect {
    fn from(bounds: Bounds<Pixels>) -> Self {
        Self {
            left: f32::from(bounds.left()).into(),
            top: f32::from(bounds.top()).into(),
            right: f32::from(bounds.right()).into(),
            bottom: f32::from(bounds.bottom()).into(),
        }
    }
}

/// Finds the nearest candidate in the given direction vector, preferring the
/// 45-degree cone and then forward distance plus twice the sideways distance.
#[doc(alias = "nearestInDirection")]
pub fn nearest_in_direction<K>(
    from: SpatialRect,
    candidates: impl IntoIterator<Item = (K, SpatialRect)>,
    [dx, dy]: [f64; 2],
) -> Option<K> {
    let cx = (from.left + from.right) / 2.;
    let cy = (from.top + from.bottom) / 2.;
    let mut best = None;
    for (key, rect) in candidates {
        let x = (rect.left + rect.right) / 2. - cx;
        let y = (rect.top + rect.bottom) / 2. - cy;
        let ahead = x * dx + y * dy;
        if ahead <= 0. {
            continue;
        }
        let aside = if dx != 0. { y.abs() } else { x.abs() };
        let rank = (aside > ahead, ahead + 2. * aside);
        if best.as_ref().is_none_or(|(_, score)| rank < *score) {
            best = Some((key, rank));
        }
    }
    best.map(|(key, _)| key)
}

/// Supplies bounds for a part and its key in the spatial group.
pub type SpatialRectReader = Rc<dyn Fn(&PartHandle, &str) -> Option<SpatialRect>>;

/// Creates an arrow movement handler that uses physical part bounds.
/// Home and End use traversal order. Modifier combinations are unhandled.
/// The default reader uses the part's latest measured layout.
#[doc(alias = "spatialMove")]
pub fn spatial_move<P>(
    rect: Option<SpatialRectReader>,
) -> impl Fn(&KeyDownEvent, RovingFocusMoveContext<P>) -> Option<SharedString> {
    move |event, context| {
        let rect = |el: &PartHandle, key: &str| {
            rect.as_ref()
                .map_or_else(|| el.bounds().map(SpatialRect::from), |read| read(el, key))
        };
        let from = &context.from;
        spatial_target(
            &event.keystroke,
            &context.items,
            |item| &item.key,
            || rect(&from.el, &from.key),
            |item| {
                (item.key != from.key)
                    .then(|| rect(&item.el, &item.key))
                    .flatten()
            },
        )
        .cloned()
    }
}

fn spatial_target<'a, T, K>(
    key: &Keystroke,
    items: &'a [T],
    id: impl Fn(&T) -> &K,
    origin: impl FnOnce() -> Option<SpatialRect>,
    rect: impl Fn(&T) -> Option<SpatialRect>,
) -> Option<&'a K> {
    let modifiers = key.modifiers;
    if modifiers.alt || modifiers.control || modifiers.platform {
        return None;
    }
    let direction = match navigation_key(&key.key)? {
        NavigationKey::Home => return items.first().map(id),
        NavigationKey::End => return items.last().map(id),
        NavigationKey::Left => [-1., 0.],
        NavigationKey::Right => [1., 0.],
        NavigationKey::Up => [0., -1.],
        NavigationKey::Down => [0., 1.],
        _ => return None,
    };
    let candidates = items
        .iter()
        .filter_map(|item| Some((id(item), rect(item)?)))
        .collect::<Vec<_>>();
    nearest_in_direction(origin()?, candidates, direction)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "grid", sdk_focus = "selection")))]
pub(crate) fn spatial_key<'a, K: PartialEq>(
    key: &Keystroke,
    from: &K,
    items: &'a [(K, Option<SpatialRect>)],
) -> Option<&'a K> {
    spatial_target(
        key,
        items,
        |item| &item.0,
        || items.iter().find(|(key, _)| key == from)?.1,
        |(key, rect)| if key != from { *rect } else { None },
    )
}

/// Focuses the nearest registered handle for a spatial keystroke.
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "grid")))]
pub(crate) fn focus_spatial_move(
    key: &Keystroke,
    from: &FocusHandle,
    items: &[(FocusHandle, SpatialRect)],
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let items = items
        .iter()
        .map(|(handle, rect)| (handle, Some(*rect)))
        .collect::<Vec<_>>();
    let Some(handle) = spatial_key(key, &from, &items) else {
        return false;
    };
    handle.focus(window, cx);
    true
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "focus")))]
mod tests {
    use super::*;
    use crate::{focus::RovingFocusItem, kernel::Parts};
    use gpui::TestAppContext;
    use std::cell::RefCell;

    #[gpui::test]
    fn spatial_move_reads_the_origin_outside_the_candidate_shelf(cx: &mut TestAppContext) {
        let parts = Parts::default();
        let (from, farther, nearer) = cx.update(|cx| {
            let mut item = |name: &str| {
                let key: SharedString = name.to_owned().into();
                RovingFocusItem {
                    el: parts.ensure("item", &format!("part-{name}").into(), cx),
                    key,
                    props: Rc::new(()),
                }
            };
            (item("origin"), item("farther"), item("nearer"))
        });
        let reads = Rc::new(RefCell::new(Vec::new()));
        let read_log = reads.clone();
        let movement = spatial_move(Some(Rc::new(move |el, key| {
            assert_eq!(el.key().as_str(), format!("part-{key}"));
            read_log
                .borrow_mut()
                .push(SharedString::from(key.to_owned()));
            let left = match key {
                "origin" => 100.,
                "farther" => 180.,
                "nearer" => 130.,
                key => panic!("unexpected rectangle for {key}"),
            };
            Some(SpatialRect {
                left,
                top: 0.,
                right: left + 10.,
                bottom: 10.,
            })
        })));
        let press = |key| {
            movement(
                &KeyDownEvent {
                    keystroke: Keystroke::parse(key).unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                RovingFocusMoveContext {
                    from: from.clone(),
                    items: vec![farther.clone(), nearer.clone()],
                    rtl: false,
                },
            )
        };

        assert_eq!(press("right").as_deref(), Some("nearer"));
        let mut measured = reads.take();
        measured.sort();
        assert_eq!(
            measured,
            ["farther", "nearer", "origin"].map(SharedString::from)
        );

        assert_eq!(press("home").as_deref(), Some("farther"));
        assert_eq!(press("end").as_deref(), Some("nearer"));
        for key in ["a", "pageup", "alt-right", "ctrl-right", "cmd-right"] {
            assert_eq!(press(key), None, "{key}");
        }
        assert!(reads.borrow().is_empty());
    }
}
