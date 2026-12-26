use super::*;
fn range_with(
    page: usize,
    page_count: usize,
    siblings: usize,
    boundaries: usize,
) -> Vec<PaginationRangeItem> {
    pagination_range(PaginationRangeOptions {
        page,
        page_count,
        siblings,
        boundaries,
    })
}
#[test]
fn pagination_range_shapes_and_bounds() {
    use PaginationRangeItem::{EllipsisEnd, EllipsisStart, Page};

    let range = |page, count| range_with(page, count, 1, 1);
    assert!(range(1, 0).is_empty());
    assert_eq!(range(1, 1), [Page(1)]);
    assert_eq!(range(1, 2), [Page(1), Page(2)]);
    assert_eq!(range(4, 7), (1..=7).map(Page).collect::<Vec<_>>());
    for page in 1..=8 {
        let expected = if page <= 4 {
            [
                Page(1),
                Page(2),
                Page(3),
                Page(4),
                Page(5),
                EllipsisEnd,
                Page(8),
            ]
        } else {
            [
                Page(1),
                EllipsisStart,
                Page(4),
                Page(5),
                Page(6),
                Page(7),
                Page(8),
            ]
        };
        assert_eq!(range(page, 8), expected);
    }
    assert_eq!(
        range(5, 10),
        [
            Page(1),
            EllipsisStart,
            Page(4),
            Page(5),
            Page(6),
            EllipsisEnd,
            Page(10)
        ]
    );
    assert_eq!(
        range(50, 100),
        [
            Page(1),
            EllipsisStart,
            Page(49),
            Page(50),
            Page(51),
            EllipsisEnd,
            Page(100)
        ]
    );
    assert_eq!(
        range(4, 10),
        [
            Page(1),
            Page(2),
            Page(3),
            Page(4),
            Page(5),
            EllipsisEnd,
            Page(10)
        ]
    );
    assert_eq!(
        range(7, 10),
        [
            Page(1),
            EllipsisStart,
            Page(6),
            Page(7),
            Page(8),
            Page(9),
            Page(10)
        ]
    );
    assert_eq!(range(0, 10), range(1, 10));
    assert_eq!(range(99, 10), range(10, 10));
    assert_eq!(range(1, 10), range(4, 10));
    assert_eq!(range(10, 10), range(7, 10));
    assert_eq!(
        range(500_000, 1_000_000),
        [
            Page(1),
            EllipsisStart,
            Page(499_999),
            Page(500_000),
            Page(500_001),
            EllipsisEnd,
            Page(1_000_000)
        ]
    );
    assert_eq!(
        range_with(1, 20, 1, 0),
        [Page(1), Page(2), Page(3), Page(4), EllipsisEnd]
    );
    assert_eq!(
        range_with(2, 20, 1, 0),
        [Page(1), Page(2), Page(3), Page(4), EllipsisEnd]
    );
    assert_eq!(
        range_with(20, 20, 1, 0),
        [EllipsisStart, Page(17), Page(18), Page(19), Page(20)]
    );
    assert_eq!(
        range_with(10, 20, 1, 2),
        [
            Page(1),
            Page(2),
            EllipsisStart,
            Page(9),
            Page(10),
            Page(11),
            EllipsisEnd,
            Page(19),
            Page(20)
        ]
    );
    assert_eq!(
        range_with(10, 20, 1, 0),
        [EllipsisStart, Page(9), Page(10), Page(11), EllipsisEnd]
    );
    for siblings in 0..=4 {
        let items = range_with(50, 100, siblings, 1);
        assert_eq!(
            items[2..items.len() - 2],
            ((50 - siblings)..=(50 + siblings))
                .map(Page)
                .collect::<Vec<_>>()
        );
    }
    for (total, size, count) in [
        (95, 10, 10),
        (100, 10, 10),
        (101, 10, 11),
        (0, 10, 1),
        (10, 0, 1),
    ] {
        assert_eq!(page_count_of(total, size), count);
    }
    assert_eq!(clamp_page(3, 0), 1);
    assert_eq!(clamp_page(0, 5), 1);
    assert_eq!(clamp_page(6, 5), 5);
}

#[test]
fn pagination_range_invariants_across_counts() {
    use PaginationRangeItem::Page;
    for (count, siblings, boundaries) in [
        (10, 1, 1),
        (100, 2, 1),
        (37, 0, 0),
        (50, 3, 2),
        (12, 1, 2),
        (1000, 1, 1),
    ] {
        let expected_len = range_with(1, count, siblings, boundaries).len();
        for page in 1..=count {
            assert_eq!(
                range_with(page, count, siblings, boundaries).len(),
                expected_len
            );
        }
    }
    for count in [1, 2, 7, 8, 9, 10, 15, 23, 64, 100] {
        for page in 1..=count {
            let items = range_with(page, count, 1, 1);
            let pages: Vec<_> = items
                .iter()
                .filter_map(|item| match item {
                    Page(page) => Some(*page),
                    _ => None,
                })
                .collect();
            assert_eq!(pages.first(), Some(&1));
            assert_eq!(pages.last(), Some(&count));
            assert!(pages.contains(&page));
            assert!(pages.windows(2).all(|pair| pair[0] < pair[1]));
            for gap in items
                .windows(3)
                .filter(|triple| !matches!(triple[1], Page(_)))
            {
                let [Page(before), _, Page(after)] = gap else {
                    panic!("adjacent gaps")
                };
                assert!(after - before > 2);
            }
        }
    }
}

use crate::kernel::{BaseSlotProps, define_primitive, part_attrs, part_state, press};
use gpui::{Context, Empty, IntoElement, Render, TestAppContext};

#[gpui::test]
fn pagination_commands_clamp_veto_and_cooperate_with_controlled_owner(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let controller = create_pagination_controller();
        let mut options = PaginationOptions {
            total: Some(95),
            page_size: Some(20),
            default_page: Some(3),
            controller: Some(controller.clone()),
            ..Default::default()
        };
        let pages = define_primitive::<PaginationApi>().create("p", options.clone());
        assert_eq!(controller.get_page_count(), Some(5));
        assert_eq!(pages.get_page(), 3);
        assert!(controller.next(Default::default(), cx));
        assert_eq!(controller.get_page(), Some(4));
        assert!(controller.last(Default::default(), cx));
        assert!(!controller.next(Default::default(), cx));
        assert!(!controller.set_page(99, Default::default(), cx));
        assert!(controller.previous(Default::default(), cx));
        assert!(controller.first(Default::default(), cx));
        assert!(!controller.previous(Default::default(), cx));
        assert!(!pages.set_page(0, Default::default(), cx));
        options.page_size = None;
        options.on_page_change = Some(Rc::new(|p, d| {
            assert_eq!(d.reason, PaginationPageChangeReason::Imperative);
            if p == 2 {
                d.cancel()
            }
        }));
        pages.set_options(options.clone());
        assert_eq!(pages.get_page_count(), 10);
        assert!(!pages.next(Default::default(), cx));
        assert_eq!(pages.get_page(), 1);
        options.page = Some(9);
        pages.set_options(options.clone());
        assert!(pages.set_page(3, Default::default(), cx));
        assert_eq!(pages.get_page(), 9);
        options.page_count = Some(4);
        pages.set_options(options.clone());
        assert_eq!(pages.get_page(), 4);
        let range = pages.range(&pages.get());
        assert!(Rc::ptr_eq(&range.items, &pages.range(&pages.get()).items));
        options.page_count = Some(10);
        pages.set_options(options);
        assert_eq!(pages.get_page(), 9);
        assert!(!Rc::ptr_eq(&range.items, &pages.range(&pages.get()).items));
    });
    assert_eq!(range_with(usize::MAX, usize::MAX, 0, 0).len(), 3);
}
struct Page;
impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
#[gpui::test]
fn pagination_step_uses_latest_page_and_keeps_disabled_link_semantics(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Page);
    cx.update(|window, cx| {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut options = PaginationOptions {
            page_count: Some(5),
            on_page_change: Some(Rc::new({
                let log = log.clone();
                move |p, d| log.borrow_mut().push((p, d.reason))
            })),
            ..Default::default()
        };
        let pages = define_primitive::<PaginationApi>().create("p", options.clone());
        let step = pages
            .part::<_, PaginationStepState>("next", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        let link = pages
            .part::<_, PaginationLinkState>(
                "link",
                BaseSlotProps::default(),
                Rc::new(PaginationLinkProps { page: 4 }),
                cx,
            )
            .unwrap();
        assert_eq!(part_attrs(&step).role, Some(Role::Button));
        assert!(!part_state(&link).current);
        press(&step).unwrap()(window, cx);
        assert_eq!(pages.get_page(), 2);
        assert_eq!(part_state(&step).page, 3);
        press(&link).unwrap()(window, cx);
        assert_eq!(pages.get_page(), 4);
        assert!(part_state(&link).current);
        assert_eq!(
            *log.borrow(),
            [
                (2, PaginationPageChangeReason::NextPress),
                (4, PaginationPageChangeReason::ItemPress)
            ]
        );
        options.get_href = Some(Rc::new(|n| format!("https://example.org/{n}").into()));
        options.disabled = true;
        pages.set_options(options.clone());
        assert_eq!(part_attrs(&step).role, Some(Role::Link));
        assert!(part_state(&step).disabled);
        press(&step).unwrap()(window, cx);
        press(&link).unwrap()(window, cx);
        assert_eq!(log.borrow().len(), 2);
        assert!(pages.next(Default::default(), cx));
        options.disabled = false;
        pages.set_options(options);
        assert!(part_state(&step).disabled);
        assert_eq!(
            part_attrs(&step).description.as_deref(),
            Some("Unavailable")
        );
    });
}

struct Links {
    controller: PaginationController,
    cancel: bool,
    disabled: bool,
}
impl Render for Links {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui::prelude::*;
        let cancel = self.cancel;
        Pagination::new()
            .controller(self.controller.clone())
            .page_count(3)
            .default_page(2)
            .disabled(self.disabled)
            .get_href(|page| format!("https://example.com/{page}").into())
            .on_page_change(move |_, details| {
                if cancel {
                    assert_eq!(details.reason, PaginationPageChangeReason::PreviousPress);
                    assert!(details.event.is_some());
                    details.cancel();
                }
            })
            .child(PaginationPrevious::new().child("Earlier"))
            .child(PaginationNext::new().child("Later"))
    }
}

#[gpui::test]
fn canceling_a_page_change_stops_link_navigation(cx: &mut TestAppContext) {
    let app = cx.clone();
    let controller = create_pagination_controller();
    let (links, cx) = cx.add_window_view(|_, _| Links {
        controller: controller.clone(),
        cancel: true,
        disabled: false,
    });
    cx.update(|window, cx| window.focus_next(cx));
    press_enter(cx);
    assert_eq!(controller.get_page(), Some(2));
    assert!(app.opened_url().is_none());
    links.update(cx, |links, cx| {
        links.cancel = false;
        cx.notify()
    });
    cx.run_until_parked();
    press_enter(cx);
    assert_eq!(controller.get_page(), Some(1));
    assert_eq!(app.opened_url().as_deref(), Some("https://example.com/1"));
}

#[gpui::test]
fn disabled_pagination_still_accepts_controller_changes(cx: &mut TestAppContext) {
    let controller = create_pagination_controller();
    let (_, cx) = cx.add_window_view(|_, _| Links {
        controller: controller.clone(),
        cancel: false,
        disabled: true,
    });
    cx.update(|window, cx| window.focus_next(cx));
    press_enter(cx);
    assert_eq!(controller.get_page(), Some(2));
    cx.update(|_, cx| assert!(controller.next(Default::default(), cx)));
    assert_eq!(controller.get_page(), Some(3));
}

#[gpui::test]
fn rtl_pagination_tabs_in_authored_order_and_opens_the_href_captured_before_change(
    cx: &mut TestAppContext,
) {
    use gpui::prelude::*;

    struct Rtl {
        controller: PaginationController,
        prefix: Rc<std::cell::Cell<&'static str>>,
        count: usize,
        page: usize,
    }

    impl Render for Rtl {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let read = self.prefix.clone();
            let update = self.prefix.clone();
            Pagination::new()
                .controller(self.controller.clone())
                .page_count(self.count)
                .page(self.page)
                .get_href(move |page| format!("https://example.com/{}/{page}", read.get()).into())
                .on_page_change(move |_, _| update.set("after"))
                .child(
                    gpui::div()
                        .flex()
                        .flex_row_reverse()
                        .child(PaginationPrevious::new().child("Previous"))
                        .child(PaginationNext::new().child("Next")),
                )
        }
    }

    let app = cx.clone();
    let controller = create_pagination_controller();
    let (view, cx) = cx.add_window_view(|_, _| Rtl {
        controller: controller.clone(),
        prefix: Rc::new(std::cell::Cell::new("before")),
        page: 3,
        count: 5,
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| window.focus_next(cx));
    press_enter(cx);
    assert_eq!(controller.get_page(), Some(3));
    assert_eq!(
        app.opened_url().as_deref(),
        Some("https://example.com/before/2")
    );
    cx.update(|window, cx| window.focus_next(cx));
    press_enter(cx);
    assert_eq!(
        app.opened_url().as_deref(),
        Some("https://example.com/after/4")
    );
    view.update(cx, |view, cx| {
        view.count = 2;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(controller.get_page(), Some(2));
    assert!(!cx.update(|_, cx| controller.next(Default::default(), cx)));
}

fn press_enter(cx: &mut gpui::VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
}
