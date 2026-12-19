use super::OptionGroup;
use crate::navigation::Item;
use gpui::{App, FocusHandle, Window};
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    ops::Range,
    rc::Rc,
};

/// An option's stable value and searchable presentation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PickerOption {
    /// Stable value used for selection and form submission.
    pub key: String,
    /// Visible text used by typeahead and search.
    pub label: String,
    /// Additional text matched by local search.
    pub keywords: Vec<String>,
    /// Whether the option is unavailable for selection.
    pub disabled: bool,
}

impl PickerOption {
    /// Creates an enabled option without extra search terms.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            keywords: Vec::new(),
            disabled: false,
        }
    }
}

/// An option with a stable key and a separate application value.
#[derive(Clone, Debug, PartialEq)]
pub struct ValuedPickerOption {
    /// Stable key and presentation metadata.
    pub option: PickerOption,
    /// Application value associated with the key.
    pub value: Value,
}

impl ValuedPickerOption {
    /// Pairs existing option metadata with an application value.
    #[must_use]
    pub fn new(option: PickerOption, value: Value) -> Self {
        Self { option, value }
    }
}

type ScoreOption = Rc<dyn Fn(&PickerOption, &str) -> i32>;

/// Local search strategy. Higher positive custom scores appear first.
#[derive(Clone, Default)]
pub enum PickerFilter {
    /// Match any substring of a label or keyword.
    #[default]
    Contains,
    /// Match prefixes of labels and keywords.
    StartsWith,
    /// Keep options in their original order, regardless of the query.
    Unfiltered,
    /// Keep positive scores in descending order; ties retain the original order.
    Ranked(ScoreOption),
}

impl std::fmt::Debug for PickerFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Contains => "Contains",
            Self::StartsWith => "StartsWith",
            Self::Unfiltered => "Unfiltered",
            Self::Ranked(_) => "Ranked(..)",
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct OptionMetadata {
    options: Vec<PickerOption>,
    values: Vec<Value>,
    pub(crate) labels_version: u64,
}

impl OptionMetadata {
    pub(crate) fn split(options: Vec<PickerOption>) -> (Vec<Item>, Self) {
        let items = options
            .iter()
            .map(|option| Item {
                label: option.label.clone(),
                disabled: option.disabled,
            })
            .collect();
        (
            items,
            Self {
                options,
                ..Self::default()
            },
        )
    }

    pub(crate) fn split_valued(options: Vec<ValuedPickerOption>) -> (Vec<Item>, Self) {
        let (options, values) = options
            .into_iter()
            .map(|entry| (entry.option, entry.value))
            .unzip();
        let (items, mut metadata) = Self::split(options);
        metadata.values = values;
        (items, metadata)
    }

    pub(crate) fn value(&self, items: &[Item], index: usize) -> Option<Value> {
        items.get(index)?;
        Some(
            self.values
                .get(index)
                .cloned()
                .unwrap_or_else(|| self.agent_key(index)),
        )
    }

    fn agent_key(&self, index: usize) -> Value {
        match self.values.get(index) {
            Some(value @ Value::Number(_))
                if value
                    .as_number()
                    .is_some_and(|n| self.options[index].key == n.to_string()) =>
            {
                value.clone()
            }
            _ => self
                .options
                .get(index)
                .map_or_else(|| index.into(), |option| option.key.clone().into()),
        }
    }

    pub(crate) fn agent_state(
        &self,
        items: &[Item],
        selected: &[usize],
        scalar: bool,
    ) -> crate::agent::State {
        let mut selected = selected.iter().map(|&index| self.agent_key(index));
        let value = if scalar {
            selected.next().unwrap_or(Value::Null)
        } else {
            Value::Array(selected.collect())
        };
        let mut state = crate::agent::choices(items, value);
        if !self.options.is_empty() {
            state.choice_labels = Some(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| (self.agent_key(i), item.label.clone()))
                    .collect(),
            );
            if let Some(disabled) = state.properties.get_mut("disabledItems") {
                *disabled = Value::Array(
                    items
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| item.disabled)
                        .map(|(i, _)| self.agent_key(i))
                        .collect(),
                );
            }
        }
        state
    }

    pub(crate) fn resolve_choice(&self, value: &Value) -> Result<Value, String> {
        if !value.is_object() {
            return Ok(value.clone());
        }
        let mut matches = self
            .values
            .iter()
            .enumerate()
            .filter(|(_, item)| *item == value);
        let (index, _) = matches.next().ok_or("Unknown option value")?;
        if matches.next().is_some() {
            return Err("Ambiguous option value".into());
        }
        Ok(self.agent_key(index))
    }

    pub(crate) fn agent_index(&self, items: &[Item], arg: &Value) -> Result<usize, String> {
        let mut matches = (0..items.len()).filter(|&i| self.agent_key(i) == *arg);
        let exact = matches.next();
        let ambiguous = || format!("Ambiguous item {arg}, use its key");
        if matches.next().is_some() {
            return Err(ambiguous());
        }
        let index = if exact.is_some() {
            exact
        } else if let Some(text) = arg.as_str() {
            let name = crate::fold(text);
            let mut labels = items
                .iter()
                .enumerate()
                .filter(|(_, item)| crate::fold(&item.label) == name);
            let label = labels.next().map(|(i, _)| i);
            if labels.next().is_some() {
                return Err(ambiguous());
            }
            label
        } else {
            None
        };
        match index {
            Some(i) if !items[i].disabled => Ok(i),
            Some(i) => Err(format!("Item {:?} is disabled", items[i].label)),
            None => Err(format!(
                "Unknown item {arg}. Available items: {}",
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| format!("{} ({})", item.label, self.agent_key(i)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    pub(crate) fn key<'a>(&'a self, items: &'a [Item], index: usize) -> &'a str {
        self.options
            .get(index)
            .map_or(items[index].label.as_str(), |option| &option.key)
    }

    fn keywords(&self, index: usize) -> &[String] {
        self.options
            .get(index)
            .map_or(&[], |option| &option.keywords)
    }

    pub(crate) fn update_labels_version(&mut self, items: &[Item], previous: &Self, old: &[Item]) {
        let changed = items.len() != old.len()
            || items.iter().enumerate().any(|(i, item)| {
                item.label != old[i].label
                    || self.key(items, i) != previous.key(old, i)
                    || self.keywords(i) != previous.keywords(i)
            });
        self.labels_version = previous.labels_version.wrapping_add(u64::from(changed));
    }

    pub(crate) fn remap(&self, old: &[Item], next: &Self, new: &[Item]) -> Vec<Option<usize>> {
        let mut positions = HashMap::<_, VecDeque<_>>::new();
        for i in 0..new.len() {
            positions.entry(next.key(new, i)).or_default().push_back(i);
        }
        (0..old.len())
            .map(|i| positions.get_mut(self.key(old, i))?.pop_front())
            .collect()
    }

    pub(crate) fn listing(
        &self,
        items: &[Item],
        groups: &[OptionGroup],
        query: &str,
        filter: &PickerFilter,
    ) -> Vec<usize> {
        if query.trim().is_empty() || matches!(filter, PickerFilter::Unfiltered) {
            return (0..items.len()).collect();
        }
        let needle = crate::fold(query.trim());
        let matches = |text: &str| {
            let text = crate::fold(text);
            match filter {
                PickerFilter::Contains => text.contains(&needle),
                _ => text.starts_with(&needle),
            }
        };
        let score = |i: usize| {
            let item = &items[i];
            let option = self.options.get(i);
            if let PickerFilter::Ranked(rank) = filter {
                return match option {
                    Some(option) => rank(option, query),
                    None => rank(
                        &PickerOption {
                            key: item.label.clone(),
                            label: item.label.clone(),
                            keywords: Vec::new(),
                            disabled: item.disabled,
                        },
                        query,
                    ),
                };
            }
            i32::from(
                matches(&item.label)
                    || option
                        .is_some_and(|option| option.keywords.iter().any(|word| matches(word))),
            )
        };
        if !matches!(filter, PickerFilter::Ranked(_)) {
            return (0..items.len()).filter(|&i| score(i) > 0).collect();
        }
        let scores: Vec<_> = (0..items.len()).map(score).collect();
        let mut entries = Vec::<(i32, Vec<usize>)>::new();
        let mut index = 0;
        let mut groups = groups.iter().peekable();
        while index < items.len() {
            let range: Range<_> = groups
                .next_if(|group| group.items.start == index)
                .map_or(index..index + 1, |group| group.items.clone());
            index = range.end;
            let mut children: Vec<_> = range.filter(|&i| scores[i] > 0).collect();
            children.sort_by_key(|&i| std::cmp::Reverse(scores[i]));
            if let Some(&first) = children.first() {
                entries.push((scores[first], children));
            }
        }
        entries.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        entries
            .into_iter()
            .flat_map(|(_, indices)| indices)
            .collect()
    }
}

#[derive(Debug, Default)]
pub(crate) struct OptionFocus {
    rows: Vec<Option<FocusHandle>>,
    removed: Vec<FocusHandle>,
    previous: Option<FocusHandle>,
}

impl OptionFocus {
    pub(crate) fn remap(&mut self, remap: &[Option<usize>], items: &[Item], skip_disabled: bool) {
        let mut rows = vec![None; items.len()];
        for (index, row) in self.rows.drain(..).enumerate() {
            let Some(handle) = row else { continue };
            if let Some(index) = remap
                .get(index)
                .copied()
                .flatten()
                .filter(|&i| !skip_disabled || !items[i].disabled)
            {
                rows[index] = Some(handle);
            } else {
                self.removed.push(handle);
            }
        }
        self.rows = rows;
    }

    pub(crate) fn sync(&mut self, items: &[Item], skip_disabled: bool, cx: &mut App) {
        self.rows.resize(items.len(), None);
        for (row, item) in self.rows.iter_mut().zip(items) {
            if skip_disabled && item.disabled {
                self.removed.extend(row.take());
            } else if row.is_none() {
                *row = Some(cx.focus_handle());
            }
        }
    }

    pub(crate) fn get(&self, index: usize) -> Option<&FocusHandle> {
        self.rows.get(index)?.as_ref()
    }

    pub(crate) fn focused(&self, window: &Window) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.as_ref().is_some_and(|focus| focus.is_focused(window)))
    }

    pub(crate) fn newly_focused(&mut self, window: &Window) -> Option<usize> {
        let index = self.focused(window);
        let current = index.and_then(|i| self.get(i)).cloned();
        (std::mem::replace(&mut self.previous, current.clone()) != current)
            .then_some(index)
            .flatten()
    }

    pub(crate) fn recover(
        &mut self,
        window: &mut Window,
        cx: &mut App,
        fallback: &FocusHandle,
        hidden: impl FnOnce(usize) -> bool,
    ) {
        if self.removed.iter().any(|handle| handle.is_focused(window))
            || self.focused(window).is_some_and(hidden)
        {
            fallback.focus(window, cx);
        }
        self.removed.clear();
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "styled_select")))]
mod tests {
    use super::*;

    #[test]
    fn keywords_match_and_custom_filter_uses_its_own_query() {
        let mut banana = PickerOption::new("banana", "Banana");
        banana.keywords.push("yellow".into());
        let (items, metadata) =
            OptionMetadata::split(vec![PickerOption::new("a", "Apple"), banana]);
        assert_eq!(
            metadata.listing(&items, &[], "yell", &PickerFilter::Contains),
            [1]
        );
        assert_eq!(
            metadata.listing(&items[..1], &[], "zzz", &PickerFilter::Unfiltered),
            [0]
        );
        let filter = PickerFilter::Ranked(Rc::new(|_, query| i32::from(query == "zzz")));
        assert_eq!(metadata.listing(&items[..1], &[], "zzz", &filter), [0]);
        assert!(
            metadata
                .listing(&items, &[], "zzz", &PickerFilter::Contains)
                .is_empty()
        );
    }

    #[test]
    fn custom_filter_ranks_matching_items_inside_their_group() {
        let (items, metadata) = OptionMetadata::split(
            ["Apple", "Blueberry", "Raspberry"]
                .map(|label| PickerOption::new(label, label))
                .into(),
        );
        let groups = [OptionGroup {
            label: "Berries".into(),
            items: 1..3,
        }];
        let filter = PickerFilter::Ranked(Rc::new(|item, query| {
            let label = item.label.to_lowercase();
            if label.starts_with(query) {
                2
            } else {
                i32::from(label.contains(query))
            }
        }));
        assert_eq!(metadata.listing(&items, &groups, "", &filter), [0, 1, 2]);
        let listing = metadata.listing(&items, &groups, "r", &filter);
        let labels: Vec<_> = listing.iter().map(|&index| &items[index].label).collect();
        assert_eq!(labels, ["Raspberry", "Blueberry"]);
        assert!(
            listing
                .iter()
                .all(|&index| groups[0].items.contains(&index))
        );
    }
}
