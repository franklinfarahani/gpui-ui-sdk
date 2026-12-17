use gpui::prelude::*;

// One line per demo on the upstream Select page, in page order. The rest wait
// for parts this crate doesn't have yet: see
// .scratch/structural-parity/issues/02-missing-select-features.md.
demos!(
    demo,
    data,
    groups,
    icons,
    typeahead,
    disabled,
    clearable,
    multiple,
    select_all,
    searchable,
    search_groups,
    async_search,
    object_values,
    virtualized,
    scrollable,
);
