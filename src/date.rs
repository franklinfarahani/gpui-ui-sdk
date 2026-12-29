//! Upstream: `date` in `@ui-sdk/core`, `packages/core/src/foundation/date/date.ts`.
//!
//! Upstream `formatDate(addDays("2024-05-01", 7), "de")` is:
//!
//! ```
//! # use gpui_ui_sdk::date::*;
//! let label = format_date(&add_days("2024-05-01", 7), Some("de"), None);
//! ```
//!
//! Forced adaptations:
//!
//! - `Intl.DateTimeFormat` and locale data → [`DateTimeFormat`] and its option
//!   types, on per-locale ICU patterns and names captured from Bun's `Intl`:
//!   Rust has no `Intl`. Calendar dates use midnight UTC. The formatter
//!   supports numeric time fields, time styles and localized era names.
//! - Intl's option unions → [`NameWidth`], [`WeekdayWidth`], [`NumericFormat`],
//!   [`MonthFormat`], [`DateStyle`], [`DateTimeFormatPartTypes`].
//! - Inline parameter types of `monthGrid` and `parseDate` → [`MonthGridOptions`],
//!   [`ParseDateOptions`]: a Rust parameter type needs a name.
//! - `toISODate(string | Date | parts)` → the [`ToISODate`] trait: one Rust
//!   parameter has one type.
//! - A thrown `RangeError` → a panic: Rust has no exceptions.
//! - Optional options and default parameters → `Option` where `undefined` means
//!   the default: Rust has no default parameters.
//! - `type` on a format part → `r#type`: a Rust keyword, kept as a raw identifier.
//!
//! Calendar dates without a date library. Dates are ISO strings (`YYYY-MM-DD`)
//! with whole-day arithmetic, and every name, order and first day of the week
//! comes from `Intl`'s locale data. Calendar and Date Picker are built on it,
//! and so can any date component of your own.

mod format;
mod intl;
mod parse;
mod plain_date;
mod week;

pub use format::{
    date_formatter, format_date, format_date_range, format_date_to_parts, month_names, today_date,
    weekday_names,
};
pub use intl::{
    DateStyle, DateTimeFormat, DateTimeFormatOptions, DateTimeFormatPart, DateTimeFormatPartTypes,
    MonthFormat, NameWidth, NumericFormat, ResolvedDateTimeFormatOptions, WeekdayWidth,
};
pub use parse::{DateField, DatePattern, ParseDateOptions, date_pattern, parse_date};
pub use plain_date::{
    DateParts, ISODate, MonthGridOptions, ToISODate, add_days, add_months, add_years, clamp_date,
    date_parts, days_between, days_in_month, end_of_month, end_of_week, is_iso_date, is_same_month,
    iso_date, month_grid, start_of_month, start_of_week, to_iso_date, weekday,
};
pub use week::first_day_of_week;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date")))]
mod tests;
