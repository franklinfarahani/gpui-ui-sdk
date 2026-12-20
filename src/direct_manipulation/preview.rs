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
    /// Initial chosen key. Use `Preview::sync` after an owner update.
    pub value: Option<String>,
    /// Receives changes to the preview and may reject them.
    pub set: Option<ChangeHandler<Option<String>, PreviewReason>>,
    /// Receives the chosen key and may reject it.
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
    value: Option<String>,
    current: Option<String>,
    gesture: Option<(Gesture, Vec<PartBounds>)>,
}

/// Creates a preview model with the current chosen option.
#[must_use]
#[doc(alias = "createPreview")]
pub fn create_preview(mut options: PreviewOptions) -> Preview {
    let value = options.value.take();
    let current = options
        .key
        .as_ref()
        .and_then(|field| field.borrow().clone());
    Preview {
        options,
        value,
        current,
        gesture: None,
    }
}

impl Preview {
    /// The committed key.
    #[must_use]
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }
    /// The previewed key.
    #[must_use]
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }
    /// Syncs a choice or preview changed outside this model.
    pub fn sync(&mut self, value: Option<String>, current: Option<String>) {
        self.value = value;
        if let Some(field) = &self.options.key {
            field.replace(current.clone());
        }
        self.current = current;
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
        if let Some(field) = &self.options.key {
            self.current = field.borrow().clone();
        }
        if next == self.current
            || self
                .options
                .set
                .as_mut()
                .is_some_and(|set| !set(next.clone(), details))
        {
            return false;
        }
        if let Some(field) = &self.options.key {
            field.replace(next.clone());
        }
        self.current = next;
        true
    }

    /// Shows an option without choosing it. The chosen or a disabled option clears the preview.
    pub fn show(&mut self, key: Option<&str>, details: Change<'_, PreviewReason>) -> bool {
        let next = key
            .filter(|key| self.enabled(key) && Some(*key) != self.value())
            .map(str::to_string);
        if !self.set(next, details) {
            return false;
        }
        if let Some(next) = self
            .current
            .as_ref()
            .filter(|_| details.reason == PreviewReason::ListNavigation)
        {
            let label = self
                .options
                .label
                .as_ref()
                .map_or_else(|| next.clone(), |label| label(next));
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
        let Some(target) = key
            .or(self.current())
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
            .is_none_or(|choose| choose(&target, details));
        if accepted {
            self.value = Some(target);
        }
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
        self.cancel();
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
        self.show(
            key.as_deref(),
            Change::new(PreviewReason::ItemHover, Some(Input::Pointer(event))),
        );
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
        if let Some(key) = landed.filter(|key| Some(*key) != self.value()) {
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

    /// Cancels a pointer scrub without choosing.
    pub fn cancel(&mut self) {
        if let Some((gesture, _)) = self.gesture.take() {
            self.clear(Change::new(
                PreviewReason::FocusOut,
                Some(Input::Pointer(gesture.down)),
            ));
        }
    }

    /// Handles Enter, Space and Escape. Route arrow navigation through the host's roving focus.
    pub fn key_down(&mut self, event: &Keystroke, key: &str) -> bool {
        match event.key.as_str() {
            "enter" | "space" => {
                let target = self.current().unwrap_or(key).to_string();
                self.choose(Some(&target), Some(Input::Key(event)));
                true
            }
            "escape" if self.dragging() => {
                self.gesture = None;
                self.clear(Change::new(
                    PreviewReason::FocusOut,
                    Some(Input::Key(event)),
                ));
                true
            }
            "escape" if self.current.is_some() => {
                self.clear(Change::new(
                    PreviewReason::EscapeKey,
                    Some(Input::Key(event)),
                ));
                true
            }
            _ => false,
        }
    }
}

fn under(parts: &[PartBounds], position: Point) -> Option<&str> {
    parts
        .iter()
        .find(|part| part.rect.contains(position))
        .map(|part| part.key.as_str())
}
