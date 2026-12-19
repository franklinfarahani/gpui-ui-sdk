use gpui::{Context, SharedString, Task};
use std::{future::Future, pin::Pin, time::Duration};

/// Current state of an options request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AsyncOptionsStatus {
    /// No outstanding request.
    #[default]
    Idle,
    /// Waiting for the debounce interval or the response.
    Loading,
    /// The loader failed. Reload or load the failed page again to retry.
    Error(SharedString),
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
#[derive(Clone, Debug)]
pub struct AsyncOptionsConfig {
    /// Delay between typing and a request.
    pub debounce: Duration,
    /// Initial query.
    pub query: String,
    /// Load the initial query at construction.
    pub immediate: bool,
    /// Minimum number of UTF-16 units after trimming.
    pub min_length: usize,
}

impl Default for AsyncOptionsConfig {
    fn default() -> Self {
        Self {
            debounce: Duration::from_millis(200),
            query: String::new(),
            immediate: false,
            min_length: 0,
        }
    }
}

type Load<T> = Pin<Box<dyn Future<Output = Result<OptionsPage<T>, SharedString>>>>;

/// Observable GPUI entity that debounces queries and loads zero-indexed pages.
pub struct AsyncOptions<T> {
    config: AsyncOptionsConfig,
    load: Box<dyn Fn(String, usize) -> Load<T>>,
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
    pub fn new<F>(
        config: AsyncOptionsConfig,
        load: impl Fn(String, usize) -> F + 'static,
        cx: &mut Context<Self>,
    ) -> Self
    where
        F: Future<Output = Result<OptionsPage<T>, SharedString>> + 'static,
    {
        let immediate = config.immediate;
        let mut state = Self {
            config,
            load: Box::new(move |query, page| Box::pin(load(query, page))),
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

    /// Returns the current query.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.config.query
    }

    /// Returns the last successful items, retained while a request is pending.
    #[must_use]
    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub(super) fn current_items(&self) -> &[T] {
        if self.items_current { &self.items } else { &[] }
    }

    /// Returns the current request status.
    #[must_use]
    pub fn status(&self) -> &AsyncOptionsStatus {
        &self.status
    }

    /// Returns whether the loader advertised another page.
    #[must_use]
    pub fn has_more(&self) -> bool {
        self.has_more
    }

    /// Starts a debounced load. Preedit text is ignored until committed.
    pub fn set_query(&mut self, query: impl Into<String>, composing: bool, cx: &mut Context<Self>) {
        let query = query.into();
        if composing || (query == self.config.query && self.task.is_some()) {
            return;
        }
        if self.config.query != query {
            self.items_current = false;
        }
        self.config.query = query;
        self.start(0, self.config.debounce, cx);
    }

    /// Immediately replaces the items with the first page of the current query.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.start(0, Duration::ZERO, cx);
    }

    /// Appends the next page if one is available. A failed page can be retried.
    pub fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.has_more && self.task.is_none() {
            self.start(self.next_page, Duration::ZERO, cx);
        }
    }

    /// Cancels a pending debounce or request, retaining previously loaded items.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.task.take().is_some() {
            self.status = AsyncOptionsStatus::Idle;
            cx.notify();
        }
    }

    fn start(&mut self, page: usize, delay: Duration, cx: &mut Context<Self>) {
        self.task.take();
        if self.config.query.trim().encode_utf16().count() < self.config.min_length {
            self.items.clear();
            self.items_current = false;
            self.has_more = false;
            self.next_page = 0;
            self.status = AsyncOptionsStatus::Idle;
            cx.notify();
            return;
        }
        self.next_page = page;
        self.status = AsyncOptionsStatus::Loading;
        let timer = cx.background_executor().timer(delay);
        self.task = Some(cx.spawn(async move |entity, cx| {
            if !delay.is_zero() {
                timer.await;
            }
            let Ok(request) = entity.read_with(cx, |state, _| {
                (state.load)(state.config.query.clone(), page)
            }) else {
                return;
            };
            let result = request.await;
            let _ = entity.update(cx, |state, cx| {
                state.task.take();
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
                    Err(error) => state.status = AsyncOptionsStatus::Error(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
