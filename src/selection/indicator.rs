//! Internal port of `foundation/selection/indicator.ts`.
//!
//! Native parts supply current layout bounds and forward pointer events. Queue
//! measurements after attachment and when the parts' layout or selection changes.

#![allow(dead_code)] // Later components use the remaining hover and geometry helpers.

use gpui::{App, Bounds, ElementId, Global, Pixels, Point, Size, point};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Orientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Direction {
    Up,
    Down,
    Left,
    Right,
}

pub(crate) fn direction_between(
    from: Option<Point<Pixels>>,
    to: Option<Point<Pixels>>,
    orientation: Orientation,
) -> Option<Direction> {
    let (from, to) = (from?, to?);
    match orientation {
        Orientation::Horizontal if to.x < from.x => Some(Direction::Left),
        Orientation::Horizontal if to.x > from.x => Some(Direction::Right),
        Orientation::Vertical if to.y < from.y => Some(Direction::Up),
        Orientation::Vertical if to.y > from.y => Some(Direction::Down),
        _ => None,
    }
}

/// Tracks hover within the current list. The adapter forwards over and leave events.
#[derive(Debug, Default)]
pub(crate) struct Hover {
    list: Option<ElementId>,
    item: Option<ElementId>,
}

pub(crate) fn track_hover() -> Hover {
    Hover::default()
}

impl Hover {
    pub(crate) fn listen(&mut self, list: Option<ElementId>) {
        if self.list != list {
            self.list = list;
            self.item = None;
        }
    }

    pub(crate) fn over(
        &mut self,
        item: ElementId,
        touch: bool,
        disabled: bool,
        enabled: bool,
    ) -> bool {
        if self.list.is_none() || touch || disabled || !enabled || self.item.as_ref() == Some(&item)
        {
            return false;
        }
        self.item = Some(item);
        true
    }

    pub(crate) fn leave(&mut self) -> bool {
        self.item.take().is_some()
    }

    pub(crate) fn hovered(
        &self,
        enabled: bool,
        contains: impl FnOnce(&ElementId) -> bool,
    ) -> Option<&ElementId> {
        self.item.as_ref().filter(|item| enabled && contains(item))
    }

    pub(crate) fn stop(&mut self) {
        self.listen(None);
    }
}

/// The list's content origin and total scrollable area, supplied by its adapter.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ListGeometry {
    pub(crate) origin: Point<Pixels>,
    pub(crate) area: Size<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct IndicatorBox {
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) right: Pixels,
    pub(crate) bottom: Pixels,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Measurement {
    /// A hidden list keeps the last write.
    Hidden,
    /// A detached list or a list without an active item clears the indicator.
    Empty,
    Item {
        list: ListGeometry,
        item: Bounds<Pixels>,
    },
}

impl Measurement {
    fn measured_box(self) -> Option<Option<IndicatorBox>> {
        match self {
            Self::Hidden => None,
            Self::Empty => Some(None),
            Self::Item { list, item } => {
                let left = item.origin.x - list.origin.x;
                let top = item.origin.y - list.origin.y;
                Some(Some(IndicatorBox {
                    bounds: Bounds {
                        origin: point(left, top),
                        size: item.size,
                    },
                    right: list.area.width - (left + item.size.width),
                    bottom: list.area.height - (top + item.size.height),
                }))
            }
        }
    }
}

type DeferredWrite = Box<dyn FnOnce(&mut App)>;
type Pending = Box<dyn FnOnce(&App) -> Option<DeferredWrite>>;

#[derive(Default)]
struct Measurements(Vec<Pending>);

impl Global for Measurements {}

type Read = dyn Fn(&App) -> Measurement;
type Write = dyn Fn(Option<IndicatorBox>, &mut App);

struct Binding {
    pending: Cell<bool>,
    read: Box<Read>,
    write: Box<Write>,
}

/// Keeps the binding alive. Drop it to cancel pending measurements and writes.
pub(crate) struct Indicator(Rc<Binding>);

pub(crate) fn bind_indicator(
    read: impl Fn(&App) -> Measurement + 'static,
    write: impl Fn(Option<IndicatorBox>, &mut App) + 'static,
    cx: &mut App,
) -> Indicator {
    let indicator = Indicator(Rc::new(Binding {
        pending: Cell::new(false),
        read: Box::new(read),
        write: Box::new(write),
    }));
    indicator.remeasure(cx);
    indicator
}

impl Indicator {
    /// Enqueues a read during the current GPUI update. All reads precede any writes.
    pub(crate) fn remeasure(&self, cx: &mut App) {
        if self.0.pending.replace(true) {
            return;
        }
        let binding = Rc::downgrade(&self.0);
        let queue = &mut cx.default_global::<Measurements>().0;
        let first = queue.is_empty();
        queue.push(Box::new(move |cx| {
            let live = binding.upgrade()?;
            live.pending.set(false);
            let measured = (live.read)(cx).measured_box()?;
            Some(Box::new(move |cx| {
                if let Some(live) = binding.upgrade() {
                    (live.write)(measured, cx);
                }
            }))
        }));
        if first {
            cx.defer(|cx| {
                let queue = std::mem::take(&mut cx.default_global::<Measurements>().0);
                let writes = queue
                    .into_iter()
                    .filter_map(|read| read(cx))
                    .collect::<Vec<_>>();
                for write in writes {
                    write(cx);
                }
            });
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "selection")))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, px, size};
    use std::cell::RefCell;

    #[gpui::test]
    fn indicators_read_every_box_before_any_writes(cx: &mut TestAppContext) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let _bindings = cx.update(|cx| {
            let bindings = [0, 1, 2].map(|index| {
                let read = Rc::clone(&calls);
                let write = Rc::clone(&calls);
                bind_indicator(
                    move |_| {
                        read.borrow_mut().push(("read", index));
                        Measurement::Empty
                    },
                    move |_, _| write.borrow_mut().push(("write", index)),
                    cx,
                )
            });
            bindings[0].remeasure(cx);
            assert!(calls.borrow().is_empty());
            bindings
        });
        assert_eq!(
            *calls.borrow(),
            [
                ("read", 0),
                ("read", 1),
                ("read", 2),
                ("write", 0),
                ("write", 1),
                ("write", 2)
            ]
        );
    }

    #[gpui::test]
    fn indicator_dropped_before_measurement_reads_nothing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            drop(bind_indicator(
                |_| panic!("dropped binding measured"),
                |_, _| panic!("dropped binding wrote"),
                cx,
            ));
        });
    }

    #[gpui::test]
    fn indicator_follows_changed_layout_after_attachment(cx: &mut TestAppContext) {
        let item_x = Rc::new(Cell::new(None));
        let writes = Rc::new(RefCell::new(Vec::new()));
        let binding = cx.update(|cx| {
            let item_x = Rc::clone(&item_x);
            let writes = Rc::clone(&writes);
            bind_indicator(
                move |_| match item_x.get() {
                    None => Measurement::Hidden,
                    Some(x) => Measurement::Item {
                        list: ListGeometry {
                            origin: point(px(5.), px(10.)),
                            area: size(px(100.), px(40.)),
                        },
                        item: Bounds {
                            origin: point(x, px(12.)),
                            size: size(px(20.), px(10.)),
                        },
                    },
                },
                move |value, _| writes.borrow_mut().push(value),
                cx,
            )
        });
        assert!(writes.borrow().is_empty());
        item_x.set(Some(px(5.)));
        cx.update(|cx| binding.remeasure(cx));
        item_x.set(Some(px(85.)));
        cx.update(|cx| binding.remeasure(cx));
        let writes = writes.borrow();
        let first = writes[0].unwrap();
        let flipped = writes[1].unwrap();
        assert_eq!(first.bounds.origin, point(px(0.), px(2.)));
        assert_eq!(first.right, px(80.));
        assert_eq!(flipped.bounds.origin, point(px(80.), px(2.)));
        assert_eq!(flipped.right, px(0.));
        assert_eq!(flipped.bottom, px(28.));
    }

    #[test]
    fn direction_uses_the_oriented_axis() {
        let first = Some(point(px(0.), px(0.)));
        let second = Some(point(px(80.), px(40.)));
        assert_eq!(
            direction_between(first, second, Orientation::Horizontal),
            Some(Direction::Right)
        );
        assert_eq!(
            direction_between(second, first, Orientation::Horizontal),
            Some(Direction::Left)
        );
        assert_eq!(
            direction_between(first, second, Orientation::Vertical),
            Some(Direction::Down)
        );
        assert_eq!(
            direction_between(second, first, Orientation::Vertical),
            Some(Direction::Up)
        );
        assert_eq!(
            direction_between(None, first, Orientation::Horizontal),
            None
        );
        assert_eq!(
            direction_between(first, first, Orientation::Horizontal),
            None
        );
    }

    #[test]
    fn hover_passes_over_touch_and_disabled_items_and_clears_on_leave() {
        let first = ElementId::from("first");
        let other = ElementId::from("other");
        let mut hover = track_hover();
        hover.listen(Some(ElementId::from("list")));
        assert!(hover.over(first.clone(), false, false, true));
        assert!(!hover.over(other.clone(), true, false, true));
        assert!(!hover.over(other.clone(), false, true, true));
        assert!(!hover.over(other, false, false, false));
        assert_eq!(hover.hovered(true, |_| true), Some(&first));
        assert!(hover.hovered(false, |_| true).is_none());
        assert!(hover.hovered(true, |_| false).is_none());
        assert!(hover.leave());
        assert!(hover.hovered(true, |_| true).is_none());
        assert!(hover.over(first.clone(), false, false, true));
        hover.listen(Some(ElementId::from("other-list")));
        assert!(hover.hovered(true, |_| true).is_none());
        hover.stop();
        assert!(!hover.over(first, false, false, true));
    }
}
