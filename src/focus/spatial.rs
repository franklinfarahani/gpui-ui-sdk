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

/// Supplies bounds for a part in a spatial group.
pub type SpatialRectReader = Rc<dyn Fn(&PartHandle) -> Option<SpatialRect>>;

/// Creates an arrow movement handler that uses physical part bounds.
/// Home and End use traversal order. Modifier combinations are unhandled.
/// The default reader uses the part's latest measured layout.
#[doc(alias = "spatialMove")]
pub fn spatial_move<P>(
    rect: Option<SpatialRectReader>,
) -> impl Fn(&KeyDownEvent, RovingFocusMoveContext<P>) -> Option<SharedString> {
    move |event, context| {
        let rect = |el: &PartHandle| {
            rect.as_ref()
                .map_or_else(|| el.bounds().map(SpatialRect::from), |read| read(el))
        };
        let items = context
            .items
            .iter()
            .map(|item| (&item.key, rect(&item.el)))
            .collect::<Vec<_>>();
        spatial_key(&event.keystroke, &&context.from.key, &items).map(|key| (*key).clone())
    }
}

pub(crate) fn spatial_key<'a, K: PartialEq>(
    key: &Keystroke,
    from: &K,
    items: &'a [(K, Option<SpatialRect>)],
) -> Option<&'a K> {
    let modifiers = key.modifiers;
    if modifiers.alt || modifiers.control || modifiers.platform {
        return None;
    }
    let direction = match navigation_key(&key.key)? {
        NavigationKey::Home => return items.first().map(|(key, _)| key),
        NavigationKey::End => return items.last().map(|(key, _)| key),
        NavigationKey::Left => [-1., 0.],
        NavigationKey::Right => [1., 0.],
        NavigationKey::Up => [0., -1.],
        NavigationKey::Down => [0., 1.],
        _ => return None,
    };
    let rect = items.iter().find(|(key, _)| key == from)?.1?;
    nearest_in_direction(
        rect,
        items
            .iter()
            .filter(|(key, _)| key != from)
            .filter_map(|(key, rect)| Some((key, (*rect)?))),
        direction,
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
