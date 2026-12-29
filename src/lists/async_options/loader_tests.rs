use super::*;
use gpui::TestAppContext;
use std::{cell::RefCell, rc::Rc};

fn async_options<T: 'static, F>(
    options: AsyncOptionsOptions,
    load: impl Fn(String, usize) -> F + 'static,
    cx: &mut Context<AsyncOptions<T>>,
) -> AsyncOptions<T>
where
    F: Future<Output = Result<OptionsPage<T>, SharedString>> + 'static,
{
    AsyncOptions::new(move |query, context| load(query, context.page), options, cx)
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
    source.update(cx, |s, cx| {
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
        assert!(s.items().is_empty());
        s.set_query("ab", false, cx);
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Loading);
    });
    cx.run_until_parked();
    source.update(cx, |s, cx| {
        assert_eq!(s.items(), ["ab"]);
        s.set_query("a ", false, cx);
        assert!(s.items().is_empty());
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
        assert_eq!(*loads.borrow(), ["ab"]);
        assert_eq!(s.get_state().query, "a ");
    });
    advance(cx, 100);
    assert_eq!(*loads.borrow(), ["ab"]);
    source.update(cx, |s, cx| {
        s.set_query("empty", false, cx);
    });
    cx.run_until_parked();
    assert_eq!(*loads.borrow(), ["ab", "empty"]);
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
    let signals = Rc::new(RefCell::new(Vec::new()));
    let source = cx.new(|cx| {
        let signals = signals.clone();
        AsyncOptions::new(
            move |query, context| {
                signals.borrow_mut().push(context.signal);
                let timer = executor.timer(Duration::from_millis(20));
                async move {
                    timer.await;
                    Ok(vec![query].into())
                }
            },
            AsyncOptionsOptions {
                debounce: Duration::ZERO,
                min_length: 2,
                ..Default::default()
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
    assert_eq!(signals.borrow().len(), 1);
    assert!(signals.borrow()[0].aborted());
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    source.read_with(cx, |s, _| {
        assert_eq!(s.get_state().query, " a ");
        assert!(s.items().is_empty());
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
    });
}

fn advance(cx: &mut TestAppContext, ms: u64) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

#[gpui::test]
fn async_options_loads_idle_preedit_only_after_commit(cx: &mut TestAppContext) {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let source = cx.new(|cx| {
        let asked = asked.clone();
        async_options(
            AsyncOptionsOptions {
                debounce: Duration::ZERO,
                ..Default::default()
            },
            move |query, _| {
                asked.borrow_mut().push(query.clone());
                async { Ok(vec![query].into()) }
            },
            cx,
        )
    });
    source.update(cx, |s, cx| {
        s.set_query("とうk", true, cx);
        s.set_query("東京", true, cx);
    });
    advance(cx, 10);
    assert!(asked.borrow().is_empty());
    source.update(cx, |s, cx| {
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
        s.set_query("東京", false, cx);
    });
    advance(cx, 10);
    assert_eq!(*asked.borrow(), ["東京"]);
}

#[gpui::test]
fn async_options_debounces_edits_and_aborts_the_inflight_answer(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let executor = cx.executor();
    let source = cx.new(|cx| {
        let calls = calls.clone();
        AsyncOptions::new(
            move |query, context| {
                let timer =
                    executor.timer(Duration::from_millis(if query == "a" { 500 } else { 100 }));
                calls.borrow_mut().push((query.clone(), context.signal));
                async move {
                    timer.await;
                    Ok(vec![format!("{query}-result")].into())
                }
            },
            AsyncOptionsOptions {
                debounce: Duration::from_millis(200),
                ..Default::default()
            },
            cx,
        )
    });
    source.update(cx, |s, cx| s.set_query("a", false, cx));
    advance(cx, 200);
    advance(cx, 50);
    assert_eq!(calls.borrow().len(), 1);
    assert!(!calls.borrow()[0].1.aborted());
    source.update(cx, |s, cx| {
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Loading);
        s.set_query("ab", false, cx);
    });
    assert!(calls.borrow()[0].1.aborted());
    advance(cx, 100);
    source.update(cx, |s, cx| s.set_query("abc", false, cx));
    advance(cx, 200);
    advance(cx, 200);
    let asked = calls.borrow();
    assert_eq!(
        asked
            .iter()
            .map(|(query, _)| query.as_str())
            .collect::<Vec<_>>(),
        ["a", "abc"]
    );
    source.read_with(cx, |s, _| {
        assert_eq!(s.get_state().query, "abc");
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
        assert_eq!(s.items(), ["abc-result"]);
    });
}

#[gpui::test]
fn async_options_reports_debounce_loading_and_cancels_before_fetch(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let source = cx.new(|cx| {
        let calls = calls.clone();
        async_options(
            AsyncOptionsOptions {
                debounce: Duration::from_millis(200),
                ..Default::default()
            },
            move |query, _| {
                calls.borrow_mut().push(query.clone());
                async { Ok(vec![query].into()) }
            },
            cx,
        )
    });
    source.update(cx, |s, cx| {
        s.set_query("b", false, cx);
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Loading);
    });
    advance(cx, 199);
    assert!(calls.borrow().is_empty());
    advance(cx, 51);
    source.update(cx, |s, cx| {
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
        assert_eq!(s.items(), ["b"]);
        s.set_query("ba", false, cx);
        s.cancel(cx);
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
    });
    advance(cx, 250);
    assert_eq!(*calls.borrow(), ["b"]);
}

#[gpui::test]
fn async_options_retains_completed_pages_during_a_new_query_and_failure(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let source = cx.new(|cx| {
        async_options(
            AsyncOptionsOptions {
                debounce: Duration::ZERO,
                ..Default::default()
            },
            move |query, page| {
                let timer = executor.timer(Duration::from_millis(1));
                async move {
                    timer.await;
                    if query == "y" {
                        return Err("offline".into());
                    }
                    Ok(OptionsPage {
                        items: vec![format!("{query}-{page}")],
                        has_more: page == 0,
                    })
                }
            },
            cx,
        )
    });
    source.update(cx, |s, cx| s.set_query("x", false, cx));
    advance(cx, 1);
    source.update(cx, |s, cx| {
        assert_eq!(s.items(), ["x-0"]);
        s.load_more(cx);
    });
    advance(cx, 1);
    source.update(cx, |s, cx| {
        assert_eq!(s.items(), ["x-0", "x-1"]);
        assert!(!s.get_state().has_more);
        s.set_query("y", false, cx);
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Loading);
        assert_eq!(s.items(), ["x-0", "x-1"]);
    });
    advance(cx, 1);
    source.read_with(cx, |s, _| {
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Error);
        assert_eq!(s.get_state().error.map(|e| e.as_ref()), Some("offline"));
        assert_eq!(s.items(), ["x-0", "x-1"]);
        assert!(!s.get_state().has_more);
    });
}

#[gpui::test]
fn immediate_loads_start_before_return_and_trim_ecmascript_space(cx: &mut TestAppContext) {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let source = cx.new(|cx| {
        let calls = calls.clone();
        async_options(
            AsyncOptionsOptions {
                immediate: true,
                query: "🌱".into(),
                min_length: 2,
                ..Default::default()
            },
            move |query, page| {
                calls.borrow_mut().push((query.clone(), page));
                async { Ok(vec![query].into()) }
            },
            cx,
        )
    });
    assert_eq!(*calls.borrow(), [("🌱".to_string(), 0)]);
    source.update(cx, |s, cx| {
        s.set_query("\u{feff}a", false, cx);
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Idle);
        s.set_query("\u{85}a", false, cx);
        assert_eq!(s.get_state().status, AsyncOptionsStatus::Loading);
        assert_eq!(calls.borrow().len(), 1);
        s.reload(cx);
        assert_eq!(calls.borrow()[1], ("\u{85}a".to_string(), 0));
    });
}

#[gpui::test]
fn cancelling_a_debounce_preserves_the_last_page_cursor(cx: &mut TestAppContext) {
    let source = cx.new(|cx| {
        async_options(
            AsyncOptionsOptions {
                immediate: true,
                ..Default::default()
            },
            |query, page| async move {
                Ok(OptionsPage {
                    items: vec![(query, page)],
                    has_more: true,
                })
            },
            cx,
        )
    });
    cx.run_until_parked();
    source.update(cx, |s, cx| {
        s.set_query("next", false, cx);
        s.cancel(cx);
        s.load_more(cx);
    });
    cx.run_until_parked();
    source.read_with(cx, |s, _| {
        assert_eq!(s.items(), [(String::new(), 0), ("next".to_string(), 1)])
    });
}
