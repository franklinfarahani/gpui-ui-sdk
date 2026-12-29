use gpui::prelude::*;

mod shared;
demos!(demo, details, feed, horizontal, status);

#[cfg(all(test, debug_assertions))]
mod tests;
