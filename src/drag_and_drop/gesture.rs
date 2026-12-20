use super::DRAG_THRESHOLD;
use crate::{direct_manipulation::Pointer, layout::Point};
#[derive(Debug)]
pub(crate) struct Gesture {
    pub(crate) down: Pointer,
    pub(crate) last: Pointer,
    started: bool,
}

impl Gesture {
    pub(crate) fn new(down: Pointer, started: bool) -> Self {
        Self {
            down,
            last: down,
            started,
        }
    }

    pub(crate) fn matches(&self, sample: Pointer) -> bool {
        self.down.id == sample.id && self.down.kind == sample.kind
    }

    pub(crate) fn offset(&self, sample: Pointer) -> Point {
        Point {
            x: sample.position.x - self.down.position.x,
            y: sample.position.y - self.down.position.y,
        }
    }

    pub(crate) fn update(&mut self, sample: Pointer) -> bool {
        let offset = self.offset(sample);
        if !self.matches(sample)
            || (!self.started
                && offset.x.abs() < f64::from(f32::from(DRAG_THRESHOLD))
                && offset.y.abs() < f64::from(f32::from(DRAG_THRESHOLD)))
        {
            return false;
        }
        self.last = sample;
        self.started = true;
        true
    }
}

pub(crate) fn can_start_or_recover_lost_release(
    gesture: Option<&Gesture>,
    sample: Pointer,
) -> bool {
    sample.accepts() && gesture.is_none_or(|gesture| gesture.down.kind == sample.kind)
}
