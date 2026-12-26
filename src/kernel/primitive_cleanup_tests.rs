use super::*;
use crate::kernel::{define_primitive, keep, release, unwatched};
use std::panic::{AssertUnwindSafe, catch_unwind};

struct CleanupFixture(PrimitiveContext<Self>);

impl Primitive for CleanupFixture {
    const NAME: &'static str = "cleanup-fixture";
    type Options = ();
    type State = usize;
    type Key = ();

    fn state(_: &()) -> usize {
        42
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self(context.clone())
    }
}

#[test]
fn primitive_destroy_runs_later_cleanup_after_both_stop_and_destroy_fail() {
    let instance = define_primitive::<CleanupFixture>().create("cleanup", ());
    let log = Rc::new(RefCell::new(Vec::new()));
    let first = log.clone();
    instance.0.when_kept(move || {
        let first = first.clone();
        Some(move || {
            first.borrow_mut().push("first stop");
            panic!("effect stop failed");
        })
    });
    let second = log.clone();
    instance.0.when_kept(move || {
        let second = second.clone();
        Some(move || second.borrow_mut().push("second stop"))
    });
    let first = log.clone();
    instance.0.on_destroy(move || {
        assert!(is_destroying());
        first.borrow_mut().push("first destroy");
        panic!("destroy callback failed");
    });
    let second = log.clone();
    instance.0.on_destroy(move || {
        assert!(is_destroying());
        second.borrow_mut().push("second destroy");
    });

    let error = catch_unwind(AssertUnwindSafe(|| instance.destroy())).unwrap_err();
    assert_eq!(error.downcast_ref::<&str>(), Some(&"effect stop failed"));
    assert!(instance.is_destroyed());
    assert!(!is_destroying());
    instance.destroy();
    keep(&instance);
    assert_eq!(
        log.borrow().as_slice(),
        [
            "first stop",
            "second stop",
            "first destroy",
            "second destroy"
        ]
    );
}

#[test]
fn release_stops_every_effect_and_can_keep_again_after_a_cleanup_panic() {
    let instance = define_primitive::<CleanupFixture>().create("release", ());
    let stop_once = Rc::new(Cell::new(true));
    instance.0.when_kept(move || {
        let stop_once = stop_once.clone();
        Some(move || {
            assert!(!stop_once.replace(false), "first stop failed");
        })
    });
    let starts = Rc::new(Cell::new(0));
    let stops = Rc::new(Cell::new(0));
    let start = starts.clone();
    let stop = stops.clone();
    instance.0.when_kept(move || {
        start.set(start.get() + 1);
        let stop = stop.clone();
        Some(move || stop.set(stop.get() + 1))
    });
    assert!(catch_unwind(AssertUnwindSafe(|| release(&instance))).is_err());
    assert_eq!((starts.get(), stops.get()), (1, 1));
    assert_eq!(instance.store().get(), 42);

    keep(&instance);
    release(&instance);
    assert_eq!((starts.get(), stops.get()), (2, 2));
}

#[test]
fn a_keep_start_panic_does_not_strand_other_registered_effects() {
    let instance = unwatched(|| define_primitive::<CleanupFixture>().create("start", ()));
    let start_once = Rc::new(Cell::new(true));
    instance.0.when_kept(move || {
        assert!(!start_once.replace(false), "first start failed");
        Some(|| {})
    });
    let starts = Rc::new(Cell::new(0));
    let stops = Rc::new(Cell::new(0));
    let start = starts.clone();
    let stop = stops.clone();
    instance.0.when_kept(move || {
        start.set(start.get() + 1);
        let stop = stop.clone();
        Some(move || stop.set(stop.get() + 1))
    });

    assert!(catch_unwind(AssertUnwindSafe(|| keep(&instance))).is_err());
    release(&instance);
    keep(&instance);
    release(&instance);
    assert_eq!((starts.get(), stops.get()), (2, 2));
}

#[test]
fn dropping_during_an_unwind_runs_cleanup_and_preserves_the_original_panic() {
    let cleaned = Rc::new(Cell::new(false));
    let error = catch_unwind(AssertUnwindSafe(|| {
        let instance = define_primitive::<CleanupFixture>().create("unwind", ());
        instance.0.on_destroy(|| panic!("cleanup panic"));
        let mark = cleaned.clone();
        instance.0.on_destroy(move || mark.set(true));
        panic!("original panic");
    }))
    .unwrap_err();
    assert_eq!(error.downcast_ref::<&str>(), Some(&"original panic"));
    assert!(cleaned.get());
}
