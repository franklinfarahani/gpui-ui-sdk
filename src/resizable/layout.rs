use super::{ResizablePanelProps, ResizableSize};
use gpui::Pixels;

const EPSILON: f32 = 0.000001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Constraints {
    pub(super) min: f32,
    pub(super) max: f32,
    pub(super) collapsed: Option<f32>,
    pub(super) default: Option<f32>,
}

impl Constraints {
    pub(super) fn of(props: &ResizablePanelProps, space: Pixels, rem: Pixels) -> Self {
        let resolve = |size: Option<ResizableSize>| size.and_then(|size| size.resolve(space, rem));
        let min = resolve(props.min_size).unwrap_or(0.).clamp(0., 100.);
        Self {
            min,
            max: resolve(props.max_size).unwrap_or(100.).clamp(min, 100.),
            collapsed: props
                .collapsible
                .then(|| resolve(props.collapsed_size).unwrap_or(0.).clamp(0., min)),
            default: resolve(props.default_size).map(|size| size.clamp(0., 100.)),
        }
    }

    pub(super) fn is_collapsed(self, size: f32) -> bool {
        self.collapsed
            .is_some_and(|collapsed| collapsed < self.min && size <= collapsed + EPSILON)
    }

    fn allowed(self, size: f32) -> bool {
        (size >= self.min - EPSILON && size <= self.max + EPSILON)
            || self
                .collapsed
                .is_some_and(|collapsed| (size - collapsed).abs() < EPSILON)
    }

    fn settle(self, target: f32, current: f32, threshold: f32) -> f32 {
        let Some(collapsed) = self.collapsed.filter(|_| target < self.min) else {
            return target.clamp(self.min, self.max);
        };
        let span = self.min - collapsed;
        let opens = if current <= collapsed {
            target > collapsed + span * (1. - threshold)
        } else {
            target >= collapsed + span * threshold
        };
        if opens { self.min } else { collapsed }
    }
}

pub(super) fn defaults(limits: &[Constraints]) -> Vec<f32> {
    let set = limits.iter().filter_map(|limit| limit.default).sum::<f32>();
    let free = limits
        .iter()
        .filter(|limit| limit.default.is_none())
        .count();
    limits
        .iter()
        .map(|limit| {
            limit
                .default
                .unwrap_or_else(|| (100. - set).max(0.) / free.max(1) as f32)
        })
        .collect()
}

pub(super) fn same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= EPSILON)
}

pub(super) fn constrain(mut sizes: Vec<f32>, limits: &[Constraints]) -> Option<Vec<f32>> {
    if sizes.len() != limits.len() || sizes.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let sum = sizes.iter().sum::<f32>();
    if sum.abs() > EPSILON && (sum - 100.).abs() > EPSILON {
        sizes.iter_mut().for_each(|value| *value *= 100. / sum);
    } else if sum.abs() <= EPSILON && !sizes.is_empty() {
        let mean = 100. / sizes.len() as f32;
        sizes.fill(mean);
    }
    for (value, limit) in sizes.iter_mut().zip(limits) {
        *value = limit.settle(*value, *value, 0.5);
    }
    let mut remaining = 100. - sizes.iter().sum::<f32>();
    for (value, limit) in sizes.iter_mut().zip(limits) {
        if remaining.abs() <= EPSILON {
            break;
        }
        if limit.is_collapsed(*value) {
            continue;
        }
        let next = (*value + remaining).clamp(limit.min, limit.max);
        remaining -= next - *value;
        *value = next;
    }
    if remaining.abs() > EPSILON && !sizes.is_empty() {
        let target = (0..sizes.len())
            .rev()
            .find(|&i| limits[i].allowed(sizes[i] + remaining))
            .or_else(|| {
                (0..sizes.len())
                    .rev()
                    .find(|&i| !limits[i].is_collapsed(sizes[i]))
            })
            .unwrap_or(sizes.len() - 1);
        sizes[target] += remaining;
    }
    Some(sizes)
}

pub(super) fn transfer(
    sizes: &[f32],
    limits: &[Constraints],
    boundary: usize,
    delta: f32,
    threshold: f32,
) -> Vec<f32> {
    let mut next = sizes.to_vec();
    if limits.len() != sizes.len()
        || boundary + 1 >= sizes.len()
        || !delta.is_finite()
        || delta.abs() < EPSILON
    {
        return next;
    }
    let forward = delta > 0.;
    let pivot = if forward { boundary } else { boundary + 1 };
    let shrinking: Box<dyn Iterator<Item = usize>> = if forward {
        Box::new(boundary + 1..sizes.len())
    } else {
        Box::new((0..=boundary).rev())
    };
    let shrinking = shrinking.collect::<Vec<_>>();
    let start = sizes[pivot];
    let room = limits[pivot].max - start;
    let capacity = shrinking
        .iter()
        .map(|&index| (sizes[index] - limits[index].collapsed.unwrap_or(limits[index].min)).max(0.))
        .sum::<f32>();
    let asked = delta.abs().min(room).min(capacity);
    let wanted = limits[pivot].settle(start + asked, start, threshold) - start;
    if wanted <= EPSILON {
        return next;
    }
    let mut given = 0.;
    for index in shrinking {
        let remaining = wanted - given;
        if remaining <= EPSILON {
            break;
        }
        let size = sizes[index];
        let limit = limits[index];
        let mut settled = limit.settle(size - remaining, size, threshold).min(size);
        if given + size - settled > room + EPSILON {
            settled = (size - remaining).max(limit.min).min(size);
        }
        given += size - settled;
        next[index] = settled;
    }
    if given <= EPSILON || !limits[pivot].allowed(start + given) {
        return sizes.to_vec();
    }
    next[pivot] = start + given;
    next
}

pub(super) fn carry(
    old_ids: &[gpui::SharedString],
    old_layout: &[f32],
    ids: &[gpui::SharedString],
    limits: &[Constraints],
) -> Vec<f32> {
    let previous = old_ids
        .iter()
        .zip(old_layout)
        .collect::<std::collections::BTreeMap<_, _>>();
    let retained = ids
        .iter()
        .map(|id| previous.get(id).copied().copied())
        .collect::<Vec<_>>();
    if retained.iter().all(Option::is_none) {
        return defaults(limits);
    }
    let retained_total: f32 = retained.iter().flatten().sum();
    let fresh = |index: usize| limits[index].default.unwrap_or(100. / ids.len() as f32);
    let taken: f32 = retained
        .iter()
        .enumerate()
        .filter(|(_, size)| size.is_none())
        .map(|(index, _)| fresh(index))
        .sum();
    retained
        .into_iter()
        .enumerate()
        .map(|(index, size)| match size {
            Some(size) if retained_total > EPSILON => {
                size / retained_total * (100. - taken).max(0.)
            }
            Some(_) => 0.,
            None => fresh(index),
        })
        .collect()
}

pub(super) fn transfer_locked(
    sizes: &[f32],
    limits: &[Constraints],
    locks: &[bool],
    boundary: usize,
    delta: f32,
    threshold: f32,
) -> Vec<f32> {
    let locked = |index| locks.get(index).copied().unwrap_or(false);
    if locked(boundary) || boundary + 1 >= sizes.len() || sizes.len() != limits.len() {
        return sizes.to_vec();
    }
    let start = (0..boundary)
        .rev()
        .find(|&index| locked(index))
        .map_or(0, |index| index + 1);
    let end = (boundary + 1..sizes.len() - 1)
        .find(|&index| locked(index))
        .map_or(sizes.len(), |index| index + 1);
    let segment = transfer(
        &sizes[start..end],
        &limits[start..end],
        boundary - start,
        delta,
        threshold,
    );
    let mut next = sizes.to_vec();
    next[start..end].copy_from_slice(&segment);
    next
}

pub(super) fn handle_bounds(
    sizes: &[f32],
    limits: &[Constraints],
    locks: &[bool],
    index: usize,
) -> (f32, f32) {
    let size = sizes[index];
    let limit = limits[index];
    let smallest = limit.collapsed.unwrap_or(limit.min);
    let at = |target| transfer_locked(sizes, limits, locks, index, target - size, 1.)[index];
    (at(smallest), at(limit.max))
}

pub(super) fn all_handle_bounds(
    sizes: &[f32],
    limits: &[Constraints],
    locks: &[bool],
) -> Vec<(f32, f32)> {
    if sizes.len() != limits.len() || sizes.len() < 2 {
        return Vec::new();
    }
    let indexes = 0..sizes.len() - 1;
    if limits
        .iter()
        .zip(sizes)
        .any(|(limit, size)| limit.collapsed.is_some() || !limit.allowed(*size))
    {
        return indexes
            .map(|index| handle_bounds(sizes, limits, locks, index))
            .collect();
    }
    let mut spare = vec![0.0; sizes.len() + 1];
    for index in (0..sizes.len()).rev() {
        spare[index] = 0.0_f32.max(sizes[index] - limits[index].min);
        if !locks.get(index).copied().unwrap_or(false) {
            spare[index] += spare[index + 1];
        }
    }
    indexes
        .map(|index| {
            let size = sizes[index];
            if locks.get(index).copied().unwrap_or(false) {
                return (size, size);
            }
            let shrink = (size - limits[index].min).min(limits[index + 1].max - sizes[index + 1]);
            let grow = (limits[index].max - size).min(spare[index + 1]);
            (size - shrink.max(0.0), size + grow.max(0.0))
        })
        .collect()
}
