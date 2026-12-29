// Upstream `platform/announce.ts`: a polite and an assertive live region, for
// text that changes without a region of its own.

use gpui::{
    AnyWindowHandle, App, Global, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowId,
    accesskit::{Live, Node, Role},
    div,
};
use std::{collections::HashMap, time::Duration};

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
    /// The target window. Defaults to the active window.
    #[doc(alias = "doc")]
    pub window: Option<AnyWindowHandle>,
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

#[derive(Default)]
struct WindowRegions(HashMap<WindowId, Regions>);

impl Global for WindowRegions {}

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

fn write(
    window: AnyWindowHandle,
    priority: AnnouncePriority,
    version: u64,
    text: SharedString,
    cx: &mut App,
) {
    let _ = window.update(cx, |_, window, cx| {
        let Some(regions) = cx
            .global_mut::<WindowRegions>()
            .0
            .get_mut(&window.window_handle().window_id())
        else {
            return;
        };
        let region = regions.region(priority);
        if region.version == version {
            region.text = text;
            window.refresh();
        }
    });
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
    #[cfg(any(test, feature = "test-support"))]
    crate::testing::record_announcement(&text, cx);
    let Some(window) = options.window.or_else(|| cx.active_window()) else {
        return;
    };
    if !cx.windows().contains(&window) {
        return;
    }
    if cx.try_global::<WindowRegions>().is_none() {
        cx.on_window_closed(|cx, id| {
            cx.global_mut::<WindowRegions>().0.remove(&id);
        })
        .detach();
    }
    let priority = options.priority;
    let region = cx
        .default_global::<WindowRegions>()
        .0
        .entry(window.window_id())
        .or_default()
        .region(priority);
    region.text = SharedString::default();
    region.version += 1;
    let version = region.version;
    // An input handler may already hold a mutable borrow of this window.
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, _| window.refresh());
    });
    cx.spawn(async move |cx| {
        cx.background_executor().timer(READ_AFTER).await;
        cx.update(|cx| write(window, priority, version, text, cx));
        cx.background_executor().timer(CLEAR_AFTER).await;
        cx.update(|cx| write(window, priority, version, SharedString::default(), cx));
    })
    .detach();
}

// AccessKit inherits liveness from the parent, even for Status and Alert.
fn set_region_liveness(node: &mut Node) {
    node.set_live(if node.role() == Role::Alert {
        Live::Assertive
    } else {
        Live::Polite
    });
    node.set_live_atomic();
}

pub(crate) fn live_region(
    id: &'static str,
    role: Role,
    text: SharedString,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(role)
        .aria_label(text)
        .a11y_synthetic_children(|tree| set_region_liveness(tree.parent_node()))
        .absolute()
        .size_0()
        .overflow_hidden()
}

/// The polite and the assertive live region, which [`announce`] writes to.
/// Render it once in each window, ahead of the first announcement, so screen
/// readers that only notice regions present before a change don't miss it.
#[doc(alias = "prepareAnnouncements")]
pub fn prepare_announcements(window: &Window, cx: &App) -> impl IntoElement {
    let regions = cx
        .try_global::<WindowRegions>()
        .and_then(|regions| regions.0.get(&window.window_handle().window_id()));
    div()
        .absolute()
        .size_0()
        .child(live_region(
            "ui-sdk-announcer-polite",
            Role::Status,
            regions
                .map(|regions| regions.polite.text.clone())
                .unwrap_or_default(),
        ))
        .child(live_region(
            "ui-sdk-announcer-assertive",
            Role::Alert,
            regions
                .map(|regions| regions.assertive.text.clone())
                .unwrap_or_default(),
        ))
}

/// What the region of `priority` says now.
#[cfg(test)]
fn announced(window: AnyWindowHandle, priority: AnnouncePriority, cx: &mut App) -> SharedString {
    cx.default_global::<WindowRegions>()
        .0
        .get_mut(&window.window_id())
        .map(|regions| regions.region(priority).text.clone())
        .unwrap_or_default()
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
mod tests;
