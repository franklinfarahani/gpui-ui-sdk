use super::*;
use crate::platform::{AnnounceOptions, AnnouncePriority, announce};

fn append_sentence(message: &mut String, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if !message.is_empty() {
        if !message.ends_with(['.', '!', '?', '…', '。', '！', '？']) {
            message.push('.');
        }
        message.push(' ');
    }
    message.push_str(text);
}

// GPUI cannot extract text from arbitrary composed elements. The queue's
// title and description supply the same fallback as Core's textFor.
pub(super) fn toast_text(toast: &Toast) -> String {
    let mut text = String::new();
    for part in [&toast.title, &toast.description].into_iter().flatten() {
        append_sentence(&mut text, part);
    }
    text
}

impl ToastRegion {
    pub(super) fn schedule_announcements(&mut self, cx: &mut Context<Self>) {
        if !self.mounted {
            return;
        }
        let mut pending = false;
        for item in &mut self.items {
            if item.visible && item.announced_version != item.toast.version {
                item.announced_version = item.toast.version;
                item.needs_announcement = true;
            }
            pending |= item.needs_announcement;
        }
        if !pending {
            self.announcements = None;
            return;
        }
        // Coalesce a burst for 100 ms, but never wait longer than 400 ms
        // from its first arrival even if the queue continues changing.
        let now = cx.background_executor().now();
        let start = self.announcements.as_ref().map_or(now, |(start, _)| *start);
        let delay = Duration::from_millis(400)
            .saturating_sub(now.saturating_duration_since(start))
            .min(Duration::from_millis(100));
        let timer = cx.background_executor().timer(delay);
        self.announcements = Some((
            start,
            cx.spawn(async move |this, cx| {
                timer.await;
                let _ = this.update(cx, |region, cx| region.flush_announcements(cx));
            }),
        ));
    }

    fn flush_announcements(&mut self, cx: &mut Context<Self>) {
        self.announcements = None;
        let mut assertive = String::new();
        let mut polite = String::new();
        for item in &mut self.items {
            if std::mem::take(&mut item.needs_announcement) && item.visible {
                let message = match item.toast.priority {
                    ToastPriority::Assertive => &mut assertive,
                    ToastPriority::Polite => &mut polite,
                };
                append_sentence(message, &toast_text(&item.toast));
            }
        }
        for (priority, message) in [
            (AnnouncePriority::Assertive, assertive),
            (AnnouncePriority::Polite, polite),
        ] {
            if !message.is_empty() {
                announce(
                    message,
                    AnnounceOptions {
                        priority,
                        window: Some(self.window),
                    },
                    cx,
                );
            }
        }
    }
}
