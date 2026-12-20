//! Snap-point resolution from upstream `foundation/motion/snap-points.ts`.
use std::fmt;

/// How far a sheet can extend along its axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SnapPoint {
    /// A fraction of the container up to one, or pixels above one.
    Number(f64),
    /// An explicit pixel length.
    Px(f64),
    /// A multiple of the root font size.
    Rem(f64),
    /// A percentage of the container.
    Percent(f64),
    /// The sheet's content size.
    Content,
}

impl From<f64> for SnapPoint {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}

impl fmt::Display for SnapPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::Px(n) => write!(f, "{n}px"),
            Self::Rem(n) => write!(f, "{n}rem"),
            Self::Percent(n) => write!(f, "{n}%"),
            Self::Content => f.write_str("content"),
        }
    }
}

/// Dimensions used to resolve a sheet's resting points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SnapPointContext {
    /// Available container space along the sheet's axis.
    pub(crate) container: f64,
    /// Natural content size along the same axis.
    pub(crate) content: f64,
    /// Root font size used for `rem` units.
    pub(crate) root_font_size: f64,
}

/// A resting point after measuring and combining coincident points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ResolvedSnapPoint {
    /// ID of the last authored point in the group.
    pub(crate) id: String,
    /// The authored point passed to callbacks.
    pub(crate) value: SnapPoint,
    /// Distance from the attached edge in pixels.
    pub(crate) extent: f64,
    /// IDs of all points represented by this entry.
    pub(crate) ids: Vec<String>,
}

/// Resolves positive resting extents in ascending order, capped by content.
/// Extents less than one pixel apart merge under the last authored value.
#[must_use]
pub(crate) fn resolve_snap_points(
    points: &[SnapPoint],
    context: SnapPointContext,
) -> Vec<ResolvedSnapPoint> {
    let mut measured = points
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(index, value)| {
            let extent = match value {
                SnapPoint::Number(n) if n <= 1.0 => n * context.container,
                SnapPoint::Number(n) | SnapPoint::Px(n) => n,
                SnapPoint::Rem(n) => n * context.root_font_size,
                SnapPoint::Percent(n) => n / 100.0 * context.container,
                SnapPoint::Content => context.content,
            };
            if extent.is_nan() || context.content.is_nan() {
                return None;
            }
            let extent = extent.min(context.content);
            (extent > 0.0).then_some((index, value, extent))
        })
        .collect::<Vec<_>>();
    measured.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut resolved: Vec<(usize, ResolvedSnapPoint)> = Vec::new();
    for (index, value, extent) in measured {
        let id = value.to_string();
        if let Some((previous_index, previous)) = resolved.last_mut()
            && extent - previous.extent < 1.0
        {
            previous.ids.push(id.clone());
            if index > *previous_index {
                *previous_index = index;
                previous.id = id;
                previous.value = value;
            }
            previous.extent = previous.extent.max(extent);
        } else {
            resolved.push((
                index,
                ResolvedSnapPoint {
                    ids: vec![id.clone()],
                    id,
                    value,
                    extent: (extent * 100.0).round() / 100.0,
                },
            ));
        }
    }
    resolved.into_iter().map(|(_, point)| point).collect()
}

/// Index of the resolved point that contains the authored ID.
#[must_use]
pub(crate) fn find_snap_index(points: &[ResolvedSnapPoint], id: &str) -> Option<usize> {
    points
        .iter()
        .position(|point| point.ids.iter().any(|candidate| candidate == id))
}

/// Whether both IDs resolve and the point is at or below the limit.
#[must_use]
pub(crate) fn is_at_or_below(points: &[ResolvedSnapPoint], point: &str, limit: &str) -> bool {
    find_snap_index(points, point)
        .zip(find_snap_index(points, limit))
        .is_some_and(|(point, limit)| point <= limit)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "motion")))]
mod tests {
    use super::*;

    #[test]
    fn snap_points_resolve_in_axis_order_with_all_upstream_units() {
        let context = SnapPointContext {
            container: 800.0,
            content: 600.0,
            root_font_size: 16.0,
        };
        let points = resolve_snap_points(
            &[
                SnapPoint::Number(0.5),
                SnapPoint::Number(1.0),
                SnapPoint::Number(100.0),
                SnapPoint::Px(80.0),
                SnapPoint::Rem(12.0),
                SnapPoint::Percent(25.0),
                SnapPoint::Content,
                SnapPoint::Number(0.0),
                SnapPoint::Px(f64::NAN),
            ],
            context,
        );
        assert_eq!(
            points.iter().map(|point| point.extent).collect::<Vec<_>>(),
            [80.0, 100.0, 192.0, 200.0, 400.0, 600.0]
        );
        assert_eq!(points[5].value, SnapPoint::Content);
        assert_eq!(find_snap_index(&points, "1"), Some(5));
        assert!(is_at_or_below(&points, "25%", "content"));
        assert!(!is_at_or_below(&points, "content", "25%"));
        assert!(!is_at_or_below(&points, "missing", "25%"));
    }

    #[test]
    fn the_last_written_snap_point_names_a_group_even_when_it_is_smaller() {
        let points = resolve_snap_points(
            &[SnapPoint::Px(50.8), SnapPoint::Px(50.1)],
            SnapPointContext {
                container: 800.0,
                content: 600.0,
                root_font_size: 16.0,
            },
        );
        assert_eq!(
            points,
            [ResolvedSnapPoint {
                id: "50.1px".into(),
                value: SnapPoint::Px(50.1),
                extent: 50.8,
                ids: vec!["50.1px".into(), "50.8px".into()],
            }]
        );
    }
}
