/// An entry in the pagination strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaginationRangeItem {
    /// A one-based page number.
    Page(usize),
    /// An omitted range before the current window.
    EllipsisStart,
    /// An omitted range after the current window.
    EllipsisEnd,
}
/// Settings for the visible page window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaginationRangeOptions {
    /// Current page, starting at one.
    pub page: usize,
    /// Total number of pages.
    #[doc(alias = "pageCount")]
    pub page_count: usize,
    /// Neighbors to show on each side.
    pub siblings: usize,
    /// Pages always shown at each end.
    pub boundaries: usize,
}
impl Default for PaginationRangeOptions {
    fn default() -> Self {
        Self {
            page: 1,
            page_count: 0,
            siblings: 1,
            boundaries: 1,
        }
    }
}
pub(super) fn clamp_page(page: usize, count: usize) -> usize {
    page.clamp(1, count.max(1))
}
pub(super) fn page_count_of(total: usize, size: usize) -> usize {
    total
        .checked_div(size)
        .map_or(1, |_| total.div_ceil(size).max(1))
}
/// Returns a stable-length strip. A gap of one page becomes that page's link.
#[must_use]
#[doc(alias = "paginationRange")]
pub fn pagination_range(options: PaginationRangeOptions) -> Vec<PaginationRangeItem> {
    let PaginationRangeOptions {
        page,
        page_count: total,
        siblings,
        boundaries,
    } = options;
    use PaginationRangeItem::{EllipsisEnd, EllipsisStart, Page};

    let around = siblings.saturating_mul(2);
    let slots = boundaries
        .saturating_mul(2)
        .saturating_add(around)
        .saturating_add(3);
    if total <= slots {
        return (1..=total).map(Page).collect();
    }
    let start = clamp_page(page, total)
        .saturating_sub(siblings)
        .clamp(boundaries + 2, total - boundaries - 1 - around);
    let end = start + around;
    let last_gap = total - boundaries;
    let mut items: Vec<_> = (1..=boundaries).map(Page).collect();
    items.push(if start > boundaries + 2 {
        EllipsisStart
    } else {
        Page(boundaries + 1)
    });
    items.extend((start..=end).map(Page));
    items.push(if end < last_gap - 1 {
        EllipsisEnd
    } else {
        Page(last_gap)
    });
    if boundaries != 0 {
        items.extend((last_gap + 1..=total).map(Page));
    }
    items
}
