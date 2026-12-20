//! State and value calculations for native controls.

/// Checkbox state. A switch can use the checked and unchecked variants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    /// The control is off.
    #[default]
    Unchecked,
    /// The control is on.
    Checked,
    /// The control represents a mixture of checked and unchecked children.
    Mixed,
}

impl CheckState {
    /// Returns the result of pressing the control. Mixed becomes checked.
    #[must_use]
    pub fn toggled(self) -> Self {
        match self {
            Self::Checked => Self::Unchecked,
            Self::Unchecked | Self::Mixed => Self::Checked,
        }
    }
}

/// Policy for opening and closing accordion panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccordionMode {
    /// At most one panel is open. Pressing it again closes it if collapsible.
    Single {
        /// Whether the open panel can be closed by pressing it.
        collapsible: bool,
    },
    /// Panels open and close independently.
    Multiple,
}

/// Ordered selection of open accordion panel keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accordion<K> {
    mode: AccordionMode,
    open: Vec<K>,
}

impl<K: PartialEq> Accordion<K> {
    /// Starts with all panels closed.
    #[must_use]
    pub fn new(mode: AccordionMode) -> Self {
        Self {
            mode,
            open: Vec::new(),
        }
    }

    /// Returns the membership policy for this selection.
    #[must_use]
    pub fn mode(&self) -> AccordionMode {
        self.mode
    }

    /// Returns the currently open panels in opening order.
    #[must_use]
    pub fn open_items(&self) -> &[K] {
        &self.open
    }

    /// Reports whether a panel is open.
    pub fn is_open(&self, key: &K) -> bool {
        self.open.contains(key)
    }

    /// Replaces the selection. In single mode only the first key counts.
    pub fn set_open_items(&mut self, keys: impl IntoIterator<Item = K>) {
        self.open.clear();
        for key in keys {
            if !self.open.contains(&key) {
                self.open.push(key);
            }
            if matches!(self.mode, AccordionMode::Single { .. }) {
                break;
            }
        }
    }

    /// Toggles a panel. Returns whether the selection changed.
    pub fn toggle(&mut self, key: K) -> bool {
        if let Some(index) = self.open.iter().position(|item| *item == key) {
            if self.mode == (AccordionMode::Single { collapsible: false }) {
                return false;
            }
            self.open.remove(index);
        } else {
            if matches!(self.mode, AccordionMode::Single { .. }) {
                self.open.clear();
            }
            self.open.push(key);
        }
        true
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "controls")))]
mod tests {
    use super::*;

    #[test]
    fn checking_does_not_leave_the_control_mixed() {
        assert_eq!(CheckState::Mixed.toggled(), CheckState::Checked);
        assert_eq!(CheckState::Checked.toggled(), CheckState::Unchecked);
        assert_eq!(CheckState::Unchecked.toggled(), CheckState::Checked);
    }

    #[test]
    fn accordion_enforces_mode_on_user_toggles() {
        let mut single = Accordion::new(AccordionMode::Single { collapsible: false });
        single.set_open_items(["a", "b"]);
        assert_eq!(single.open_items(), &["a"]);
        assert!(!single.toggle("a"));
        assert!(single.toggle("b"));
        assert_eq!(single.open_items(), &["b"]);
        let mut collapsible = Accordion::new(AccordionMode::Single { collapsible: true });
        assert!(collapsible.toggle("a"));
        assert!(collapsible.toggle("a"));
        assert!(!collapsible.is_open(&"a"));
        let mut multiple = Accordion::new(AccordionMode::Multiple);
        multiple.set_open_items(["a", "b", "a"]);
        assert_eq!(multiple.open_items(), &["a", "b"]);
        assert!(multiple.toggle("a"));
        assert_eq!(multiple.open_items(), &["b"]);
    }
}
