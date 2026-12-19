// Upstream `platform/announce.ts`: a polite and an assertive live region, for
// text that changes without a region of its own.

use gpui::{
    App, Global, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, accesskit::Role, div,
};
use std::time::Duration;

/// How urgently a screen reader reads an announcement: `Polite` waits for a
/// pause, `Assertive` interrupts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnnouncePriority {
    /// Read once the screen reader is idle.
    #[default]
    #[doc(alias = "polite")]
    Polite,
    /// Read at once.
    #[doc(alias = "assertive")]
    Assertive,
}

/// Options for [`announce`]: upstream's inline `{ priority }`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnnounceOptions {
    /// How urgently it's read. Defaults to `Polite`.
    pub priority: AnnouncePriority,
}

#[derive(Default)]
struct Region {
    text: SharedString,
    // Which announcement the region's timers belong to: a newer one replaces them.
    version: u64,
}

#[derive(Default)]
struct Regions {
    polite: Region,
    assertive: Region,
}

impl Global for Regions {}

impl Regions {
    fn region(&mut self, priority: AnnouncePriority) -> &mut Region {
        match priority {
            AnnouncePriority::Polite => &mut self.polite,
            AnnouncePriority::Assertive => &mut self.assertive,
        }
    }
}

// Screen readers only notice text that changes after the region exists, and
// the same text twice only after it was cleared.
const READ_AFTER: Duration = Duration::from_millis(100);
// Text left in the region is read again later as page content, so it goes once
// there was time to read it.
const CLEAR_AFTER: Duration = Duration::from_millis(7000);

fn write(priority: AnnouncePriority, version: u64, text: SharedString, cx: &mut App) {
    let region = cx.default_global::<Regions>().region(priority);
    if region.version == version {
        region.text = text;
        cx.refresh_windows();
    }
}

/// Has screen readers read `text` once they're idle, or at once with
/// `priority: Assertive`. The same text twice is read twice. The live region
/// empties again after seven seconds. The regions are the element
/// [`prepare_announcements`] returns, which a window renders once.
pub fn announce(text: impl Into<SharedString>, options: AnnounceOptions, cx: &mut App) {
    let text = text.into();
    if text.is_empty() {
        return;
    }
    let priority = options.priority;
    let region = cx.default_global::<Regions>().region(priority);
    region.text = SharedString::default();
    region.version += 1;
    let version = region.version;
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(READ_AFTER).await;
        cx.update(|cx| write(priority, version, text, cx));
        cx.background_executor().timer(CLEAR_AFTER).await;
        cx.update(|cx| write(priority, version, SharedString::default(), cx));
    })
    .detach();
}

/// The polite and the assertive live region, which [`announce`] writes to.
/// Render it once in each window, ahead of the first announcement, so screen
/// readers that only notice regions present before a change don't miss it.
#[doc(alias = "prepareAnnouncements")]
pub fn prepare_announcements(cx: &App) -> impl IntoElement {
    let region = |id: &'static str, role, text: Option<&SharedString>| {
        div()
            .id(id)
            .role(role)
            .aria_label(text.cloned().unwrap_or_default())
            .absolute()
            .size_0()
            .overflow_hidden()
    };
    let regions = cx.try_global::<Regions>();
    div()
        .absolute()
        .size_0()
        .child(region(
            "ui-sdk-announcer-polite",
            Role::Status,
            regions.map(|regions| &regions.polite.text),
        ))
        .child(region(
            "ui-sdk-announcer-assertive",
            Role::Alert,
            regions.map(|regions| &regions.assertive.text),
        ))
}

/// What the region of `priority` says now.
#[cfg(test)]
pub(crate) fn announced(priority: AnnouncePriority, cx: &mut App) -> SharedString {
    cx.default_global::<Regions>().region(priority).text.clone()
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
mod tests;
