use super::*;
use gpui::TestAppContext;
use std::{cell::RefCell, rc::Rc};

fn async_options<T: 'static, F>(
    mut options: AsyncOptionsOptions<T>,
    load: impl Fn(String, usize) -> F + 'static,
    cx: &mut Context<AsyncOptions<T>>,
) -> AsyncOptions<T>
where
    F: Future<Output = Result<OptionsPage<T>, SharedString>> + 'static,
{
    options.load = Box::new(move |query, context| Box::pin(load(query, context.page)));
    AsyncOptions::new(options, cx)
}

#[gpui::test]
fn async_options_retries_failed_or_cancelled_pages_for_the_current_query(cx: &mut TestAppContext) {
    let fail = Rc::new(std::cell::Cell::new(false));
    let source = cx.new(|cx| {
        let fail = fail.clone();
        async_options(
            AsyncOptionsOptions {
                debounce: Duration::ZERO,
                ..Default::default()
            },
            move |query, page| {
                let fail = fail.replace(false);
                async move {
                    if fail {
                        Err("offline".into())
                    } else {
                        Ok(OptionsPage {
                            items: vec![format!("{query}-{page}")],
                            has_more: true,
                        })
                    }
                }
            },
            cx,
        )
    });
    source.update(cx, |s, cx| s.set_query("x", false, cx));
    cx.run_until_parked();
    fail.set(true);
    source.update(cx, |s, cx| s.load_more(cx));
    cx.run_until_parked();
    source.update(cx, |s, cx| {
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Error);
        assert_eq!(s.get_state().error.map(|e| e.as_ref()), Some("offline"));
        assert_eq!(s.items(), ["x-0"]);
        s.load_more(cx);
    });
    cx.run_until_parked();
    source.update(cx, |s, cx| {
        assert_eq!(s.items(), ["x-0", "x-1"]);
        s.load_more(cx);
        s.cancel(cx);
        s.load_more(cx);
    });
    cx.run_until_parked();
    source.update(cx, |s, cx| {
        assert_eq!(s.items(), ["x-0", "x-1", "x-2"]);
        fail.set(true);
        s.set_query("y", false, cx);
    });
    cx.run_until_parked();
    source.update(cx, |s, cx| {
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Error);
        assert_eq!(s.get_state().error.map(|e| e.as_ref()), Some("offline"));
        s.load_more(cx);
    });
    cx.run_until_parked();
    source.read_with(cx, |s, _| assert_eq!(s.items(), ["y-0"]));
}

#[gpui::test]
fn async_options_short_queries_skip_immediate_reload_and_clear_loaded_items(
    cx: &mut TestAppContext,
) {
    let loads = Rc::new(RefCell::new(Vec::new()));
    let source = cx.new(|cx| {
        let loads = loads.clone();
        async_options(
            AsyncOptionsOptions {
                min_length: 2,
                query: "a".into(),
                immediate: true,
                debounce: Duration::ZERO,
                ..Default::default()
            },
            move |query: String, _| {
                loads.borrow_mut().push(query.clone());
                async move {
                    let page = (query != "empty").then(|| OptionsPage::from(vec![query]));
                    Ok(page.into())
                }
            },
            cx,
        )
    });
    source.update(cx, |s, cx| s.reload(cx));
    cx.run_until_parked();
    assert!(loads.borrow().is_empty());
    source.update(cx, |s, cx| s.set_query("ab", false, cx));
    cx.run_until_parked();
    source.update(cx, |s, cx| {
        assert_eq!(s.items(), ["ab"]);
        s.set_query(" ", false, cx);
        assert!(s.items().is_empty());
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
        assert_eq!(*loads.borrow(), ["ab"]);
        s.set_query("empty", false, cx);
    });
    cx.run_until_parked();
    source.read_with(cx, |s, _| {
        assert!(s.items().is_empty());
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
    });
}

#[gpui::test]
fn async_options_replace_stale_requests_and_append_pages(cx: &mut TestAppContext) {
    let source = cx.new(|cx| {
        async_options(
            AsyncOptionsOptions {
                immediate: true,
                query: "slow".into(),
                ..Default::default()
            },
            |query, page| async move {
                if query == "slow" {
                    std::future::pending::<()>().await;
                }
                Ok(OptionsPage {
                    items: vec![format!("{query} {page}")],
                    has_more: page == 0,
                })
            },
            cx,
        )
    });
    cx.run_until_parked();
    source.update(cx, |source, cx| source.set_query("new", false, cx));
    source.update(cx, |source, cx| source.set_query("unfinished", true, cx));
    assert_eq!(
        source.read_with(cx, |source, _| source.get_state().status),
        AsyncOptionsStatus::Loading
    );
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    source.update(cx, |source, cx| source.load_more(cx));
    cx.run_until_parked();
    source.read_with(cx, |source, _| {
        assert_eq!(source.items(), &["new 0", "new 1"]);
        assert_eq!(source.get_state().status, AsyncOptionsStatus::Idle);
        assert!(!source.get_state().has_more);
    });
}

#[gpui::test]
fn async_options_short_query_cancels_the_current_request(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let source = cx.new(|cx| {
        async_options(
            AsyncOptionsOptions {
                debounce: Duration::ZERO,
                min_length: 2,
                ..Default::default()
            },
            move |query: String, _| {
                let timer = executor.timer(Duration::from_millis(20));
                async move {
                    timer.await;
                    Ok(vec![query].into())
                }
            },
            cx,
        )
    });
    source.update(cx, |s, cx| s.set_query("abc", false, cx));
    cx.run_until_parked();
    source.update(cx, |s, cx| {
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Loading);
        s.set_query(" a ", false, cx);
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
    });
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    source.read_with(cx, |s, _| {
        assert_eq!(s.get_state().query, " a ");
        assert!(s.items().is_empty());
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
    });
}
