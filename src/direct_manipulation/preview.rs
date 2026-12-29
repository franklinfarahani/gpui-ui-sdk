use super::*;

/// Why an option preview changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewReason {
    /// A pointer pressed or slid over an option.
    #[doc(alias = "item-hover")]
    ItemHover,
    /// Focus navigated to a new option.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// Escape dismissed the preview.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// Focus or a pointer left the options.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// An option was chosen or pressed.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Programmatic change.
    #[doc(alias = "imperative")]
    Imperative,
}

type PreviewChoice = Box<dyn FnMut(&str, Change<'_, PreviewReason>) -> bool>;

/// Preview and selection policies.
#[derive(Default)]
pub struct PreviewOptions {
    /// Native store field holding the preview, separate from the chosen value.
    pub key: Option<std::rc::Rc<std::cell::RefCell<Option<String>>>>,
    /// Slot whose option bounds are sampled on press.
    pub slot: Option<crate::kernel::SlotName>,
    /// Reads the owner's currently chosen key.
    pub value: Option<Box<dyn Fn() -> Option<String>>>,
    /// Writes a controlled preview change to the shared `key` field.
    /// Return false to reject it. Omit this callback to let Preview write the field.
    pub set: Option<ChangeHandler<Option<String>, PreviewReason>>,
    /// Writes the chosen key. Return false to reject it.
    pub choose: Option<PreviewChoice>,
    /// Disables previewing and choosing a key.
    pub disabled: Option<KeyFilter>,
    /// Labels a key for announcements.
    pub label: Option<KeyLabel>,
    /// Formats the keyboard preview announcement using the label.
    pub message: Option<KeyLabel>,
    /// Receives keyboard preview announcements.
    pub announce: Option<Announce>,
}

impl std::fmt::Debug for PreviewOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewOptions").finish_non_exhaustive()
    }
}

/// Option preview, separate from the selected value.
#[derive(Debug)]
pub struct Preview {
    options: PreviewOptions,
    current: Option<String>,
    gesture: Option<(Gesture, Vec<PartBounds>)>,
}

/// Creates a preview model with the current chosen option.
#[must_use]
#[doc(alias = "createPreview")]
pub fn create_preview(options: PreviewOptions) -> Preview {
    Preview {
        options,
        current: None,
        gesture: None,
    }
}

impl Preview {
    /// The owner's committed key.
    #[must_use]
    pub fn value(&self) -> Option<String> {
        self.options.value.as_ref().and_then(|value| value())
    }

    /// The previewed key, read from the owner when a field is provided.
    #[must_use]
    pub fn current(&self) -> Option<String> {
        match &self.options.key {
            Some(field) => field.borrow().clone(),
            None => self.current.clone(),
        }
    }

    fn enabled(&self, key: &str) -> bool {
        !key.is_empty()
            && self
                .options
                .disabled
                .as_ref()
                .is_none_or(|disabled| !disabled(key))
    }

    fn set(&mut self, next: Option<String>, details: Change<'_, PreviewReason>) -> bool {
        if next == self.current() {
            return false;
        }
        if let Some(set) = &mut self.options.set {
            return set(next, details);
        }
        if let Some(field) = &self.options.key {
            field.replace(next);
        } else {
            self.current = next;
        }
        true
    }

    /// Shows an option without choosing it. The chosen or a disabled option clears the preview.
    pub fn show(&mut self, key: Option<&str>, details: Change<'_, PreviewReason>) -> bool {
        let next = key.filter(|key| self.enabled(key) && Some(*key) != self.value().as_deref());
        if !self.set(next.map(str::to_string), details) {
            return false;
        }
        if let Some(next) = next.filter(|_| details.reason == PreviewReason::ListNavigation) {
            let label = self
                .options
                .label
                .as_ref()
                .map_or_else(|| next.to_string(), |label| label(next));
            let text = self.options.message.as_ref().map_or_else(
                || format!("Previewing {label}. Enter to keep it."),
                |message| message(&label),
            );
            say(
                &mut self.options.announce,
                text,
                AnnouncementPriority::Polite,
            );
        }
        true
    }

    /// Clears the preview. Use the focus-out reason when focus leaves the group.
    pub fn clear(&mut self, details: Change<'_, PreviewReason>) -> bool {
        self.set(None, details)
    }

    /// Chooses an explicit key or the current preview, then clears a valid preview.
    pub fn choose(&mut self, key: Option<&str>, event: Option<Input<'_>>) -> bool {
        let current = self.current();
        let Some(target) = key
            .or(current.as_deref())
            .filter(|key| self.enabled(key))
            .map(str::to_string)
        else {
            return false;
        };
        let details = Change::new(PreviewReason::ItemPress, event);
        let accepted = self
            .options
            .choose
            .as_mut()
            .is_some_and(|choose| choose(&target, details));
        self.clear(details);
        accepted
    }

    /// Whether the pointer is pressed and can slide across options.
    #[must_use]
    pub fn dragging(&self) -> bool {
        self.gesture.is_some()
    }

    /// Starts a scrub using the measured parts of the configured option slot.
    pub fn pointerdown(&mut self, event: Pointer, key: &str, parts: &crate::kernel::Parts) -> bool {
        let Some(slot) = self.options.slot else {
            return false;
        };
        let options: Vec<_> = parts
            .all(slot)
            .into_iter()
            .filter_map(|part| {
                Some(PartBounds {
                    key: part.key().to_string(),
                    rect: part.bounds()?.into(),
                })
            })
            .collect();
        self.pointer_down(event, key, &options)
    }

    /// Previews the pressed option and snapshots bounds for scrubbing.
    /// Route each press once. A repeated primary press of the same kind recovers a lost release.
    pub fn pointer_down(&mut self, event: Pointer, key: &str, options: &[PartBounds]) -> bool {
        if !can_start_or_recover_lost_release(
            self.gesture.as_ref().map(|(gesture, _)| gesture),
            event,
        ) {
            return false;
        }
        self.cancel_from_press();
        self.gesture = Some((Gesture::new(event, true), options.to_vec()));
        self.show(
            Some(key),
            Change::new(PreviewReason::ItemHover, Some(Input::Pointer(event))),
        );
        true
    }

    /// Previews the first option whose captured bounds contain the pointer.
    pub fn pointer_move(&mut self, event: Pointer) {
        let Some((gesture, parts)) = &mut self.gesture else {
            return;
        };
        if !gesture.update(event) {
            return;
        }
        let key = under(parts, event.position).map(str::to_string);
        if key != self.current() {
            self.show(
                key.as_deref(),
                Change::new(PreviewReason::ItemHover, Some(Input::Pointer(event))),
            );
        }
    }

    /// Chooses the option under the release point, or clears outside the options.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the gesture was checked just before.
    pub fn pointer_up(&mut self, event: Pointer) -> bool {
        if self
            .gesture
            .as_ref()
            .is_none_or(|(gesture, _)| !gesture.matches(event))
        {
            return false;
        }
        let (_, parts) = self.gesture.take().unwrap();
        let landed = under(&parts, event.position);
        let input = Some(Input::Pointer(event));
        let value = self.value();
        if let Some(key) = landed.filter(|key| Some(*key) != value.as_deref()) {
            return self.choose(Some(key), input);
        }
        self.clear(Change::new(
            if landed.is_some() {
                PreviewReason::ItemPress
            } else {
                PreviewReason::FocusOut
            },
            input,
        ));
        false
    }

    /// Cancels the scrub if this pointer owns it.
    pub fn pointer_cancel(&mut self, event: Pointer) -> bool {
        if self
            .gesture
            .as_ref()
            .is_none_or(|(gesture, _)| !gesture.matches(event))
        {
            return false;
        }
        self.gesture = None;
        self.clear(Change::new(
            PreviewReason::FocusOut,
            Some(Input::Pointer(event)),
        ));
        true
    }

    /// Cancels a pointer scrub without choosing, such as on host focus loss.
    pub fn cancel(&mut self) {
        if let Some((gesture, _)) = &self.gesture {
            self.pointer_cancel(gesture.last);
        }
    }

    fn cancel_from_press(&mut self) {
        if let Some((gesture, _)) = &self.gesture {
            self.pointer_cancel(gesture.down);
        }
    }

    /// Handles Enter, Space and Escape. Route arrow navigation through the host's roving focus.
    pub fn key_down(&mut self, event: &Keystroke, key: &str) -> bool {
        match event.key.as_str() {
            "enter" | "space" => {
                let target = self.current().unwrap_or_else(|| key.to_string());
                self.choose(Some(&target), Some(Input::Key(event)));
                true
            }
            "escape" => {
                // The drag listener handles Escape before option keydown.
                if let Some((gesture, _)) = self.gesture.take() {
                    self.clear(Change::new(
                        PreviewReason::FocusOut,
                        Some(Input::Pointer(gesture.last)),
                    ));
                } else if self.current().is_some() {
                    self.clear(Change::new(
                        PreviewReason::EscapeKey,
                        Some(Input::Key(event)),
                    ));
                } else {
                    return false;
                }
                true
            }
            _ => false,
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel_from_press();
    }
}

fn under(parts: &[PartBounds], position: Point) -> Option<&str> {
    parts
        .iter()
        .find(|part| part.rect.contains(position))
        .map(|part| part.key.as_str())
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "direct_manipulation")))]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn preview_reads_owner_fields_and_does_not_publish_an_unapplied_proposal() {
        let previewed = Rc::new(RefCell::new(None));
        let chosen = Rc::new(RefCell::new(Some("light".to_string())));
        let read = chosen.clone();
        let write = chosen.clone();
        let mut preview = create_preview(PreviewOptions {
            key: Some(previewed.clone()),
            value: Some(Box::new(move || read.borrow().clone())),
            set: Some(Box::new(|_, _| true)),
            choose: Some(Box::new(move |key, _| {
                write.replace(Some(key.to_string()));
                true
            })),
            ..Default::default()
        });
        let details = Change::new(PreviewReason::Imperative, None);
        assert!(preview.show(Some("dark"), details));
        assert_eq!(preview.current(), None);
        previewed.replace(Some("blue".into()));
        assert_eq!(preview.current().as_deref(), Some("blue"));
        assert!(preview.choose(None, None));
        assert_eq!(preview.value().as_deref(), Some("blue"));
        assert_eq!(preview.current().as_deref(), Some("blue"));
        chosen.replace(Some("dark".into()));
        previewed.replace(None);
        assert!(!preview.show(Some("dark"), details));
    }

    #[test]
    fn preview_proposes_navigation_then_clears_with_item_press_after_enter() {
        let previewed = Rc::new(RefCell::new(None));
        let write = previewed.clone();
        let chosen = Rc::new(RefCell::new(Some("light".to_string())));
        let read = chosen.clone();
        let commit = chosen.clone();
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = events.clone();
        let mut preview = create_preview(PreviewOptions {
            key: Some(previewed),
            value: Some(Box::new(move || read.borrow().clone())),
            set: Some(Box::new(move |next, details| {
                recorded.borrow_mut().push(details.reason);
                write.replace(next);
                true
            })),
            choose: Some(Box::new(move |key, _| {
                commit.replace(Some(key.to_string()));
                true
            })),
            ..Default::default()
        });
        assert!(preview.show(
            Some("dark"),
            Change::new(PreviewReason::ListNavigation, None)
        ));
        assert_eq!(preview.value().as_deref(), Some("light"));
        assert_eq!(preview.current().as_deref(), Some("dark"));
        let enter = Keystroke::parse("enter").unwrap();
        assert!(preview.key_down(&enter, "dark"));
        assert_eq!(preview.value().as_deref(), Some("dark"));
        assert_eq!(preview.current(), None);
        assert_eq!(
            *events.borrow(),
            [PreviewReason::ListNavigation, PreviewReason::ItemPress]
        );
    }

    #[test]
    fn preview_rejected_choice_still_clears_the_preview() {
        let mut preview = create_preview(PreviewOptions {
            choose: Some(Box::new(|_, _| false)),
            ..Default::default()
        });
        let details = Change::new(PreviewReason::Imperative, None);
        assert!(preview.show(Some("dark"), details));
        assert!(!preview.choose(None, None));
        assert_eq!(preview.current(), None);
    }

    #[test]
    fn preview_only_owner_can_cancel_and_drop_clears_active_scrub() {
        let previewed = Rc::new(RefCell::new(None));
        let mut preview = create_preview(PreviewOptions {
            key: Some(previewed.clone()),
            ..Default::default()
        });
        let press = Pointer::mouse(Point { x: 20., y: 10. }, Default::default());
        assert!(preview.pointer_down(press, "dark", &[]));
        let foreign = Pointer {
            id: press.id + 1,
            ..press
        };
        assert!(!preview.pointer_cancel(foreign));
        assert!(preview.dragging());
        drop(preview);
        assert_eq!(previewed.borrow().as_deref(), None);
    }

    #[test]
    fn preview_focus_loss_reports_the_latest_pointer_position() {
        let current = Rc::new(RefCell::new(None));
        let field = current.clone();
        let canceled_at = Rc::new(RefCell::new(None));
        let record = canceled_at.clone();
        let mut preview = create_preview(PreviewOptions {
            key: Some(current),
            set: Some(Box::new(move |next, details| {
                field.replace(next);
                if details.reason == PreviewReason::FocusOut
                    && let Some(Input::Pointer(pointer)) = details.event
                {
                    record.replace(Some(pointer.position));
                }
                true
            })),
            ..Default::default()
        });
        let press = Pointer::mouse(Point { x: 20., y: 10. }, Default::default());
        let position = Point { x: 25., y: 10. };
        assert!(preview.pointer_down(
            press,
            "dark",
            &[PartBounds {
                key: "dark".into(),
                rect: Rect {
                    left: 0.,
                    top: 0.,
                    right: 50.,
                    bottom: 20.,
                },
            }]
        ));
        preview.pointer_move(Pointer { position, ..press });
        preview.cancel();
        assert_eq!(*canceled_at.borrow(), Some(position));
        assert_eq!(preview.current(), None);
    }
}
