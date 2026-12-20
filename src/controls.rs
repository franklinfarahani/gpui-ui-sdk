//! State and value calculations for native controls.

/// A rating made up of equally sized selectable parts within each star.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rating {
    stars: u32,
    parts: u32,
    value: Option<f64>,
}

impl Rating {
    /// Creates an unset rating. The reciprocal of `step` rounds to the nearest
    /// whole number of parts per star, with a minimum of one.
    #[must_use]
    pub fn new(stars: u32, step: f64) -> Option<Self> {
        let parts = step.recip().round().max(1.0);
        if !step.is_finite() || step <= 0.0 || parts > f64::from(u32::MAX) {
            return None;
        }
        Some(Self {
            stars,
            parts: parts as u32,
            value: None,
        })
    }

    /// Returns the selected score, if any.
    #[must_use]
    pub fn value(self) -> Option<f64> {
        self.value
    }

    /// Sets a grid score from zero through the maximum, or clears the selection.
    /// Returns whether the score was accepted.
    pub fn set_value(&mut self, value: Option<f64>) -> bool {
        let Some(value) = value else {
            self.value = None;
            return true;
        };
        let parts = f64::from(self.parts);
        let score = crate::number::round_to((value * parts).round() / parts, 4);
        if !value.is_finite()
            || (score - value).abs() >= 0.0001
            || score < 0.0
            || score > f64::from(self.stars)
        {
            return false;
        }
        self.value = Some(score);
        true
    }

    /// Returns the score selected by a fractional pointer position inside a one-based star.
    #[must_use]
    pub fn pointer_score(self, star: u32, fraction: f64) -> Option<f64> {
        if star == 0 || star > self.stars || !fraction.is_finite() {
            return None;
        }
        let parts = f64::from(self.parts);
        let part = (fraction.clamp(0.0, 1.0) * parts).floor() + 1.0;
        Some(crate::number::round_to(
            f64::from(star - 1) + part.min(parts) / parts,
            4,
        ))
    }

    /// Returns the filled fraction of a one-based star, using a preview score if supplied.
    #[must_use]
    pub fn fill(self, star: u32, preview: Option<f64>) -> f64 {
        if star == 0 || star > self.stars {
            return 0.0;
        }
        let score = preview.or(self.value).unwrap_or(0.0);
        crate::number::round_to(score - f64::from(star - 1), 4).clamp(0.0, 1.0)
    }
}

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

/// Open state of a standalone disclosure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Disclosure {
    /// Whether the panel is open.
    pub open: bool,
}

impl Disclosure {
    /// Flips the panel's open state and returns the new state.
    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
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
    fn rating_accepts_available_parts_and_previews_fill() {
        let mut rating = Rating::new(5, 0.5).unwrap();
        assert_eq!(rating.value(), None);
        assert_eq!(rating.pointer_score(3, 0.25), Some(2.5));
        assert_eq!(rating.pointer_score(3, 0.5), Some(3.0));
        assert!(rating.set_value(Some(2.5)));
        assert!(!rating.set_value(Some(2.25)));
        assert_eq!(rating.fill(3, None), 0.5);
        assert_eq!(rating.fill(4, Some(4.0)), 1.0);
        assert_eq!(rating.value(), Some(2.5));
        assert!(rating.set_value(Some(0.0)));
        assert_eq!(rating.value(), Some(0.0));
        assert!(rating.set_value(None));
        assert_eq!(rating.value(), None);
    }

    #[test]
    fn checking_and_disclosure() {
        assert_eq!(CheckState::Mixed.toggled(), CheckState::Checked);
        assert_eq!(CheckState::Checked.toggled(), CheckState::Unchecked);
        assert_eq!(CheckState::Unchecked.toggled(), CheckState::Checked);
        let mut disclosure = Disclosure::default();
        assert!(disclosure.toggle());
        assert!(!disclosure.toggle());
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
