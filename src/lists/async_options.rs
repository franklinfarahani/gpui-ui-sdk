//! Asynchronous option loading from `foundation/lists/async-options.ts`.
//!
//! Create an entity with [`create_async_options`] and call
//! [`AsyncOptions::set_query`] to schedule a load. GPUI tasks replace promises
//! and are cancelled when dropped. GPUI observations batch state notifications.

use gpui::{App, AppContext, Context, Entity, SharedString, Subscription, Task};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{future::Future, pin::Pin, time::Duration};

/// Current state of an options request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AsyncOptionsStatus {
    /// No outstanding request.
    #[default]
    #[doc(alias = "idle")]
    Idle,
    /// Waiting for the debounce interval or the response.
    #[doc(alias = "loading")]
    Loading,
    /// The loader failed. Reload or load the failed page again to retry.
    #[doc(alias = "error")]
    Error,
}

/// Items returned for one page of a query.
#[derive(Clone, Debug)]
pub struct OptionsPage<T> {
    /// Results on this page.
    pub items: Vec<T>,
    /// Whether another page can be loaded.
    pub has_more: bool,
}

impl<T> From<Vec<T>> for OptionsPage<T> {
    fn from(items: Vec<T>) -> Self {
        Self {
            items,
            has_more: false,
        }
    }
}

impl<T> From<Option<OptionsPage<T>>> for OptionsPage<T> {
    fn from(page: Option<OptionsPage<T>>) -> Self {
        page.unwrap_or_else(|| Vec::new().into())
    }
}

/// Configuration for the first load and subsequent query changes.
#[derive(Debug)]
pub struct AsyncOptionsOptions {
    /// Delay between typing and a request.
    pub debounce: Duration,
    /// Initial query.
    pub query: String,
    /// Load the initial query at construction.
    pub immediate: bool,
    /// Minimum number of UTF-16 units after trimming.
    #[doc(alias = "minLength")]
    pub min_length: usize,
}

impl Default for AsyncOptionsOptions {
    fn default() -> Self {
        Self {
            debounce: Duration::from_millis(200),
            query: String::new(),
            immediate: false,
            min_length: 0,
        }
    }
}

/// Cancellation signal for a page request.
#[derive(Clone, Debug, Default)]
pub struct AsyncOptionsSignal(Arc<AtomicBool>);

impl AsyncOptionsSignal {
    /// Whether the request was cancelled.
    #[must_use]
    pub fn aborted(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Context passed to the asynchronous page loader.
#[derive(Clone, Debug)]
pub struct AsyncOptionsContext {
    /// Signals a cancelled request.
    pub signal: AsyncOptionsSignal,
    /// Zero-based page requested by the caller.
    pub page: usize,
}

/// Current async option data.
#[derive(Clone, Copy, Debug)]
pub struct AsyncOptionsState<'a, T> {
    /// Current query text.
    pub query: &'a str,
    /// Most recent results.
    pub items: &'a [T],
    /// Current request phase.
    pub status: AsyncOptionsStatus,
    /// Last failure, cleared when loading again.
    pub error: Option<&'a SharedString>,
    /// Whether the loader indicated another page exists.
    #[doc(alias = "hasMore")]
    pub has_more: bool,
}

/// Callback that loads a single page of options.
type AsyncOptionsLoader<T> = Box<dyn Fn(String, AsyncOptionsContext) -> Load<T>>;

/// Future returned by a native page loader.
type Load<T> = Pin<Box<dyn Future<Output = Result<OptionsPage<T>, SharedString>>>>;

/// Observable GPUI entity that debounces queries and loads zero-indexed pages.
pub struct AsyncOptions<T> {
    config: AsyncOptionsOptions,
    load: AsyncOptionsLoader<T>,
    signal: Option<AsyncOptionsSignal>,
    error: Option<SharedString>,
    items: Vec<T>,
    items_current: bool,
    status: AsyncOptionsStatus,
    next_page: usize,
    has_more: bool,
    task: Option<Task<()>>,
}

impl<T> std::fmt::Debug for AsyncOptions<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AsyncOptions")
            .field("config", &self.config)
            .field("items_current", &self.items_current)
            .field("status", &self.status)
            .field("next_page", &self.next_page)
            .field("has_more", &self.has_more)
            .field("task", &self.task)
            .finish_non_exhaustive()
    }
}

impl<T: 'static> AsyncOptions<T> {
    /// Creates an entity using an asynchronous loader. Dropping the request
    /// future cancels obsolete work before it can update the results.
    pub(crate) fn new<F>(
        load: impl Fn(String, AsyncOptionsContext) -> F + 'static,
        config: AsyncOptionsOptions,
        cx: &mut Context<Self>,
    ) -> Self
    where
        F: Future<Output = Result<OptionsPage<T>, SharedString>> + 'static,
    {
        let immediate = config.immediate;
        let mut state = Self {
            config,
            load: Box::new(move |query, context| Box::pin(load(query, context))),
            signal: None,
            error: None,
            items: Vec::new(),
            items_current: false,
            status: AsyncOptionsStatus::Idle,
            next_page: 0,
            has_more: false,
            task: None,
        };
        if immediate {
            state.reload(cx);
        }
        state
    }

    /// Reads the current items, text and request status.
    #[must_use]
    #[doc(alias = "getState")]
    pub fn get_state(&self) -> AsyncOptionsState<'_, T> {
        AsyncOptionsState {
            query: &self.config.query,
            items: &self.items,
            status: self.status,
            error: self.error.as_ref(),
            has_more: self.has_more,
        }
    }

    /// Subscribes to status or item changes. Dropping the subscription disconnects it.
    pub fn subscribe(
        source: &Entity<Self>,
        mut listener: impl FnMut(&mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        cx.observe(source, move |_, cx| listener(cx))
    }

    /// Returns the last successful items, retained while a request is pending.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn items(&self) -> &[T] {
        &self.items
    }

    pub(crate) fn current_items(&self) -> &[T] {
        if self.items_current { &self.items } else { &[] }
    }

    /// Starts a debounced load. Preedit text is ignored until committed.
    #[doc(alias = "setQuery")]
    pub fn set_query(&mut self, query: impl Into<String>, composing: bool, cx: &mut Context<Self>) {
        let query = query.into();
        if composing || (query == self.config.query && self.task.is_some()) {
            return;
        }
        if self.config.query != query {
            self.items_current = false;
        }
        self.config.query = query;
        self.start(0, true, cx);
    }

    /// Immediately replaces the items with the first page of the current query.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.start(0, false, cx);
    }

    /// Appends the next page if one is available. A failed page can be retried.
    #[doc(alias = "loadMore")]
    pub fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.has_more && self.task.is_none() {
            self.start(self.next_page, false, cx);
        }
    }

    /// Cancels a pending debounce or request, retaining previously loaded items.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.stop() {
            self.status = AsyncOptionsStatus::Idle;
            cx.notify();
        }
    }

    fn stop(&mut self) -> bool {
        if let Some(signal) = self.signal.take() {
            signal.0.store(true, Ordering::Relaxed);
        }
        self.task.take().is_some()
    }

    fn start(&mut self, page: usize, debounce: bool, cx: &mut Context<Self>) {
        self.stop();
        self.error = None;
        if self
            .config
            .query
            .trim_matches(crate::text::js_space)
            .encode_utf16()
            .count()
            < self.config.min_length
        {
            self.items.clear();
            self.items_current = false;
            self.has_more = false;
            self.next_page = 0;
            self.status = AsyncOptionsStatus::Idle;
            cx.notify();
            return;
        }
        if debounce {
            // A canceled timer has not started page zero or changed the retry cursor.
            self.status = AsyncOptionsStatus::Loading;
            let timer = cx.background_executor().timer(self.config.debounce);
            self.task = Some(cx.spawn(async move |entity, cx| {
                timer.await;
                let _ = entity.update(cx, |state, cx| state.run(page, cx));
            }));
            cx.notify();
        } else {
            self.run(page, cx);
        }
    }

    fn run(&mut self, page: usize, cx: &mut Context<Self>) {
        self.next_page = page;
        self.status = AsyncOptionsStatus::Loading;
        let signal = AsyncOptionsSignal::default();
        self.signal = Some(signal.clone());
        let request = (self.load)(
            self.config.query.clone(),
            AsyncOptionsContext { signal, page },
        );
        self.task = Some(cx.spawn(async move |entity, cx| {
            let result = request.await;
            let _ = entity.update(cx, |state, cx| {
                state.task.take();
                state.signal.take();
                match result {
                    Ok(result) => {
                        if page == 0 {
                            state.items = result.items;
                            state.items_current = true;
                        } else {
                            state.items.extend(result.items);
                        }
                        state.next_page = page + 1;
                        state.has_more = result.has_more;
                        state.status = AsyncOptionsStatus::Idle;
                    }
                    Err(error) => {
                        state.error = Some(error);
                        state.status = AsyncOptionsStatus::Error;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl<T> Drop for AsyncOptions<T> {
    fn drop(&mut self) {
        if let Some(signal) = self.signal.take() {
            signal.0.store(true, Ordering::Relaxed);
        }
    }
}

/// Creates a native async options source. GPUI owns its observation and task lifetime.
/// Pass the loader first. It starts immediately on reload and after the debounce
/// interval on edits. The signal is aborted when another request replaces it.
///
/// ```
/// use gpui_ui_sdk::async_options::{AsyncOptionsOptions, create_async_options};
/// # fn example(cx: &mut gpui::App) {
/// let source = create_async_options(
///     |query, context| async move {
///         Ok(vec![format!("{query} page {}", context.page)].into())
///     },
///     AsyncOptionsOptions::default(),
///     cx,
/// );
/// # }
/// ```
#[must_use]
#[doc(alias = "createAsyncOptions")]
pub fn create_async_options<T: 'static, F>(
    load: impl Fn(String, AsyncOptionsContext) -> F + 'static,
    options: AsyncOptionsOptions,
    cx: &mut App,
) -> Entity<AsyncOptions<T>>
where
    F: Future<Output = Result<OptionsPage<T>, SharedString>> + 'static,
{
    cx.new(|cx| AsyncOptions::new(load, options, cx))
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists", sdk_focus = "search")))]
mod loader_tests;
