//! Frame-scoped hit testing and drag ownership for the three draft models.

use super::*;
use crate::kernel::{InputEvent, PartHandle, Subscription};
use gpui::{App, Bounds, MouseDownEvent, Pixels, Point, Window};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    hash::Hash,
    rc::Rc,
};

type HitPath = dyn Fn(Point<Pixels>, &Window, &App) -> Option<Vec<ScrollTarget>>;
type TargetsList<K> = RefCell<Vec<(K, Rc<PartHandle>)>>;

/// Native scroll configuration for a drag.
#[derive(Clone, Default)]
pub enum DragScroll {
    /// Use enclosing SDK scrollports, starting with the innermost.
    #[default]
    Auto,
    /// Do not scroll.
    Disabled,
    /// Supply a hit path each frame, excluding the dragged item. Include
    /// any plain GPUI containers outside the SDK.
    Custom(DragScrollOptions, Rc<HitPath>),
}
impl std::fmt::Debug for DragScroll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Disabled => "Disabled",
            Self::Auto => "Auto",
            Self::Custom(..) => "Custom",
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Targets<K>(Rc<TargetsList<K>>);
impl<K> Default for Targets<K> {
    fn default() -> Self {
        Self(Rc::default())
    }
}
impl<K: Clone + Eq + Hash + 'static> Targets<K> {
    pub(super) fn label(&self, key: &K) -> Option<String> {
        let part = self.get(key)?;
        let text = part.rendered_text.borrow();
        let explicit = part.explicit_label.borrow();
        let attrs = crate::kernel::Attrs {
            label: explicit.clone(),
            ..Default::default()
        };
        (text.is_some() || explicit.is_some())
            .then(|| crate::text::label_of(text.as_deref().unwrap_or_default(), &attrs))
    }

    pub(crate) fn bind(&self, key: K, part: Rc<PartHandle>) -> Subscription {
        let entries = self.0.clone();
        entries.borrow_mut().push((key.clone(), part.clone()));
        Subscription::new(move || {
            let mut entries = entries.borrow_mut();
            if let Some(at) = entries
                .iter()
                .position(|(k, p)| k == &key && Rc::ptr_eq(p, &part))
            {
                entries.remove(at);
            }
        })
    }
    pub(super) fn bind_item(&self, key: K, part: Rc<PartHandle>) -> Subscription {
        part.focus_children.get_or_init(Default::default);
        self.bind(key, part)
    }

    pub(super) fn move_focus(
        &self,
        key: &K,
        window: &Window,
        cx: &App,
    ) -> Option<impl Fn(&Window, &App) -> Option<gpui::FocusHandle> + use<K>> {
        let row = self.get(key)?;
        let active = window.focused(cx)?;
        if !row.focus().contains_focused(window, cx) {
            return None;
        }
        let index = row.focus_children.get().and_then(|children| {
            children
                .controls()
                .iter()
                .position(|part| part.focus() == &active)
        });
        let items = Rc::downgrade(&self.0);
        let key = key.clone();
        Some(move |window: &Window, _: &App| {
            let row = Targets(items.upgrade()?).get(&key)?;
            let child = index.and_then(|at| {
                let children = row.focus_children.get()?.controls();
                Some(children.get(at)?.focus().clone())
            });
            let target = child.unwrap_or_else(|| active.clone());
            if target.is_rendered(window) && row.focus().contains(&target, window) {
                Some(target)
            } else {
                Some(row.focus().clone())
            }
        })
    }

    pub(super) fn in_render_order(&self) -> Vec<Rc<PartHandle>> {
        self.map_render_order(|(_, part)| part.clone())
    }

    pub(crate) fn keys_in_render_order(&self) -> Vec<K> {
        self.map_render_order(|(key, _)| key.clone())
    }

    fn map_render_order<R>(&self, map: impl FnMut(&(K, Rc<PartHandle>)) -> R) -> Vec<R> {
        let entries = self.0.borrow();
        let mut seen = HashSet::new();
        let mut parts: Vec<_> = entries
            .iter()
            .rev()
            .filter(|(key, _)| seen.insert(key))
            .collect();
        parts.reverse();
        crate::kernel::in_document_order_by(&mut parts, |(_, part)| part);
        parts.into_iter().map(map).collect()
    }

    pub(crate) fn measured(&self) -> Vec<(K, Bounds<Pixels>)> {
        let entries = self.0.borrow();
        let mut seen = HashSet::new();
        let mut measured: Vec<_> = entries
            .iter()
            .rev()
            .filter(|&entry| seen.insert(&entry.0))
            .filter_map(|(key, part)| Some((key.clone(), part.bounds()?)))
            .collect();
        measured.reverse();
        measured
    }
    pub(crate) fn get(&self, key: &K) -> Option<Rc<PartHandle>> {
        self.0
            .borrow()
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, p)| p.clone())
    }
    pub(crate) fn scrollports(&self, ignored: Option<&PartHandle>) -> Vec<ScrollTarget> {
        // Resolve the moving element from the current registration on every
        // frame. Its original handle may have been rebound or unmounted.
        let mut seen = HashSet::new();
        let ignored = ignored.map(|part| std::ptr::from_ref(part) as usize);
        let mut targets = Vec::new();
        let entries = self.0.borrow();
        let mut keys = HashSet::new();
        let parts: Vec<_> = entries
            .iter()
            .rev()
            .filter(|&entry| keys.insert(&entry.0))
            .map(|(_, part)| part)
            .collect();
        for part in parts.into_iter().rev() {
            let path = part.scroll_path.borrow();
            let fallback = [(Rc::as_ptr(part) as usize, part.scroll().clone())];
            let ports = path
                .as_ref()
                .map_or(fallback.as_slice(), |path| path.0.as_slice());
            for (depth, (id, handle)) in ports.iter().enumerate().rev() {
                if !seen.insert(*id) {
                    break; // This port and its parents were collected together.
                }
                if Some(*id) == ignored {
                    continue;
                }
                targets.push((
                    std::cmp::Reverse(depth),
                    ScrollTarget {
                        id: *id,
                        handle: handle.clone(),
                        inset: ScrollInset::default(),
                    },
                ));
            }
        }
        targets.sort_by_key(|(depth, _)| *depth);
        targets.into_iter().map(|(_, target)| target).collect()
    }
}

/// Only a mounted binding owns its gesture. The controller observes it weakly
/// so dropping the listener can still cancel the draft.
#[derive(Debug, Default)]
pub(super) struct DragSession(RefCell<Option<super::pointer::WeakDragBinding>>);

// Past an edge, keep scrolling only ports that are still registered.
fn automatic_path(
    mut ports: Vec<ScrollTarget>,
    pointer: Point<Pixels>,
    previous: &mut Vec<usize>,
) -> Vec<ScrollTarget> {
    let hit = |port: &ScrollTarget| port.handle.bounds().contains(&pointer);
    if ports.iter().any(hit) {
        ports.retain(hit);
    } else {
        ports.retain(|port| previous.contains(&port.id));
    }
    previous.clear();
    previous.extend(ports.iter().map(|port| port.id));
    ports
}

pub(super) fn begin_move<T>(
    owner: &RefCell<T>,
    state: impl FnOnce(&T) -> (&DragSession, Option<bool>),
    prepare: impl FnOnce(&T) -> Option<DragBinding>,
) -> Option<DragBinding> {
    use super::pointer::{DragSource, WeakDragBinding};

    let model = owner.borrow();
    let (session, pointer_draft) = state(&model);
    let previous = session
        .0
        .borrow()
        .as_ref()
        .and_then(WeakDragBinding::upgrade);
    let source = previous.as_ref().and_then(DragBinding::source);
    if matches!(source, Some(DragSource::Touch | DragSource::TouchHold))
        || pointer_draft.is_some_and(|pointer| !pointer || source != Some(DragSource::Mouse))
    {
        return None;
    }

    // Only a valid primary press on a measured part proves a missed release.
    // Its pickup waits for motion, after the old draft has rolled back.
    let binding = prepare(&model)?;
    session.0.replace(Some(binding.downgrade()));
    drop(model);
    if let Some(previous) = previous {
        previous.stop();
    }
    Some(binding)
}

#[expect(
    clippy::too_many_arguments,
    reason = "The models share this gesture lifecycle with distinct pickup, tracking and release callbacks"
)]
pub(crate) fn begin<T: 'static>(
    owner: &Rc<RefCell<T>>,
    event: &MouseDownEvent,
    part: &PartHandle,
    preview: bool,
    scroll: &DragScroll,
    targets: impl Fn(&T) -> Vec<ScrollTarget> + 'static,
    start: impl Fn(&mut T) -> Option<usize> + 'static,
    track: impl Fn(&mut T, Point<Pixels>, &super::scroll::FrameDelta) + 'static,
    finish: impl Fn(&mut T, Option<InputEvent>, Option<(&mut Window, &mut App)>) + 'static,
) -> Option<DragBinding> {
    if !is_drag_press(event) {
        return None;
    }
    let bounds = part.bounds()?;
    let origin = event.position;
    let current = Rc::new(Cell::new(origin));
    let ghost = Rc::new(Cell::new(None));
    let draw = ghost.clone();
    let started = Rc::downgrade(owner);
    let moved = started.clone();
    let ended = started.clone();
    let track = Rc::new(track);
    let scroller = if matches!(scroll, DragScroll::Disabled) {
        None
    } else {
        let options = match scroll {
            DragScroll::Custom(opts, _) => opts.clone(),
            _ => DragScrollOptions::default(),
        };
        let pointer = current.clone();
        let scroll_owner = moved.clone();
        let update = track.clone();
        let scroller = AutoScroll::for_drag(options, move |delta| {
            if let Some(owner) = scroll_owner.upgrade() {
                update(&mut owner.borrow_mut(), pointer.get(), delta);
            }
        });
        Some(match scroll {
            DragScroll::Custom(_, path) => {
                let path = path.clone();
                scroller.with_hit_path(move |p, w, c| path(p, w, c))
            }
            _ => {
                let owner = moved.clone();
                let previous = RefCell::new(Vec::new());
                scroller.with_hit_path(move |p, _, _| {
                    let Some(owner) = owner.upgrade() else {
                        return Some(Vec::new());
                    };
                    let ports = targets(&owner.borrow());
                    Some(automatic_path(ports, p, &mut previous.borrow_mut()))
                })
            }
        })
    };
    let stop = scroller.clone();
    let release_scroll = scroller.clone();
    let paint = draw.clone();
    let clear = draw.clone();
    let live = Rc::new(Cell::new(false));
    let active = live.clone();
    let released = live.clone();
    let finish = Rc::new(finish);
    let rollback = finish.clone();
    let weak = Rc::downgrade(owner);
    let last_move = Rc::new(RefCell::new(None));
    let sample_event = last_move.clone();
    let mut binding = bind_drag(BindDragOptions {
        threshold: DRAG_THRESHOLD,
        cancel_on_escape: true,
        on_start: Some(Box::new(move |_, _, _| {
            let Some(count) = started
                .upgrade()
                .and_then(|owner| start(&mut owner.borrow_mut()))
            else {
                return false;
            };
            active.set(true);
            if preview {
                let mut ghost = bind_drag_preview(bounds, origin);
                ghost.count = count;
                paint.set(Some(ghost));
            }
            true
        })),
        on_move: Some(Box::new(move |sample, window, _| {
            let Some(owner) = moved.upgrade() else {
                return;
            };
            let point = gpui::point(sample.x, sample.y);
            sample_event.replace(Some(sample.event));
            current.set(point);
            if let Some(mut preview) = draw.get() {
                preview.r#move(point);
                draw.set(Some(preview));
            }
            if let Some(scroll) = &scroller {
                scroll.update(point, None, window);
            }
            track(&mut owner.borrow_mut(), point, &Default::default());
            window.refresh();
        })),
        on_end: Some(Box::new(move |end, window, cx| {
            if let Some(scroll) = &stop {
                scroll.stop();
            }
            clear.set(None);
            if released.replace(false)
                && let Some(owner) = ended.upgrade()
            {
                let last = last_move.take();
                finish(
                    &mut owner.borrow_mut(),
                    match end {
                        DragEnd::Canceled(..) => None,
                        DragEnd::Released(_, event) => last.or(event),
                    },
                    Some((window, cx)),
                );
            }
            window.refresh();
        })),
        ..Default::default()
    });
    binding.set_preview(ghost.clone());
    binding.on_release(Subscription::new(move || {
        ghost.set(None);
        if let Some(scroll) = release_scroll {
            scroll.stop();
        }
        if live.replace(false)
            && let Some(owner) = weak.upgrade()
            && let Ok(mut owner) = owner.try_borrow_mut()
        {
            rollback(&mut owner, None, None);
        }
    }));
    binding.press(event).then_some(binding)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drag_and_drop")))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, point, px, size};

    #[test]
    fn past_the_edge_only_registered_ancestors_continue_scrolling() {
        let target = |id| ScrollTarget {
            id,
            handle: gpui::ScrollHandle::new(),
            inset: Default::default(),
        };
        let outside = point(px(-1.), px(-1.));
        let mut previous = vec![1, 2, 3];
        let path = automatic_path(vec![target(3), target(4)], outside, &mut previous);
        assert_eq!(path.len(), 1);
        assert_eq!(path[0].id, 3);
        assert!(automatic_path(vec![target(2)], outside, &mut previous).is_empty());
    }

    #[gpui::test]
    fn a_rebound_drag_key_uses_only_the_latest_measured_part_and_scrollport(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            let parts = crate::kernel::Parts::default();
            let original = parts.ensure("item", &"original".into(), cx);
            let neighbor = parts.ensure("item", &"neighbor".into(), cx);
            let replacement = parts.ensure("item", &"replacement".into(), cx);
            let bounds = |y| Bounds::new(point(px(0.), px(y)), size(px(50.), px(40.)));
            original.measure(bounds(0.));
            neighbor.measure(bounds(40.));
            replacement.measure(bounds(80.));
            let targets = Targets::default();
            let before = targets.bind("card", original.clone());
            let _neighbor = targets.bind("neighbor", neighbor.clone());
            assert_eq!(
                targets.measured(),
                [("card", bounds(0.)), ("neighbor", bounds(40.))]
            );
            let _after = targets.bind("card", replacement.clone());
            assert_eq!(
                targets.measured(),
                [("neighbor", bounds(40.)), ("card", bounds(80.))]
            );
            assert!(Rc::ptr_eq(&targets.get(&"card").unwrap(), &replacement));
            let ids: Vec<_> = targets
                .scrollports(None)
                .iter()
                .map(|port| port.id)
                .collect();
            assert_eq!(
                ids,
                [
                    Rc::as_ptr(&neighbor) as usize,
                    Rc::as_ptr(&replacement) as usize
                ]
            );
            let ports = targets.scrollports(targets.get(&"card").as_deref());
            assert_eq!(ports.len(), 1);
            assert_eq!(ports[0].id, Rc::as_ptr(&neighbor) as usize);
            drop(before);
            assert_eq!(
                targets.measured(),
                [("neighbor", bounds(40.)), ("card", bounds(80.))]
            );
        });
    }
}
