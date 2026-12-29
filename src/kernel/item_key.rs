use gpui::SharedString;

/// The default key of a value, which [`item_key`] uses when no
/// `item_to_value` is given.
///
/// Upstream reads an object's `value` or `id` at runtime
/// (`kernel/item-key.ts`). Rust can't read a field a type doesn't declare, so
/// an item type implements this and returns that field. Strings pass through,
/// arrays join their entries with commas, and `None` is `""` even with a custom key.
///
/// ```
/// # use gpui::SharedString;
/// # use gpui_ui_sdk::kernel::{ItemKey, item_key};
/// struct Fruit {
///     id: u32,
///     label: &'static str,
/// }
///
/// impl ItemKey for Fruit {
///     fn item_key(&self) -> SharedString {
///         self.id.to_string().into()
///     }
/// }
///
/// let apple = Fruit { id: 7, label: "Apple" };
/// assert_eq!(item_key(&apple, None), "7");
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no default item key",
    label = "upstream `itemKey` reads this value's `value` or `id`",
    note = "implement `ItemKey` for `{Self}` to return its `value` or `id`, even when supplying `item_to_value`"
)]
pub trait ItemKey {
    /// The key: an object's `value` or `id`, or the value as a string.
    fn item_key(&self) -> SharedString;

    /// Whether this represents a missing item, which bypasses `item_to_value`.
    /// Ordinary items, including an empty string, are present.
    #[must_use]
    fn is_null_item(&self) -> bool {
        false
    }
}

/// A string for any value: ids, form values and lookups use it. Strings pass
/// through, objects use their `value` or `id` ([`ItemKey`]), unless
/// `item_to_value` says otherwise.
///
/// Upstream's `String(value)` fallback, `"[object Object]"` for an object
/// with neither field, has no counterpart: a type without a key doesn't
/// implement [`ItemKey`].
///
/// ```
/// # use gpui_ui_sdk::kernel::item_key;
/// assert_eq!(item_key("apple", None), "apple");
/// assert_eq!(item_key(&Some(3), None), "3");
/// assert_eq!(item_key(&None::<i32>, None), "");
/// ```
#[doc(alias = "itemKey")]
pub fn item_key<T: ItemKey + ?Sized>(
    value: &T,
    item_to_value: Option<&dyn Fn(&T) -> SharedString>,
) -> SharedString {
    if value.is_null_item() {
        return SharedString::default();
    }
    match item_to_value {
        Some(item_to_value) => item_to_value(value),
        None => value.item_key(),
    }
}

impl ItemKey for str {
    fn item_key(&self) -> SharedString {
        SharedString::new(self)
    }
}

impl ItemKey for String {
    fn item_key(&self) -> SharedString {
        SharedString::new(self.as_str())
    }
}

impl ItemKey for SharedString {
    fn item_key(&self) -> SharedString {
        self.clone()
    }
}

macro_rules! forwarded {
    ($($ty:ty),*) => {$(
        impl<T: ItemKey + ?Sized> ItemKey for $ty {
            fn item_key(&self) -> SharedString {
                (**self).item_key()
            }
            fn is_null_item(&self) -> bool {
                (**self).is_null_item()
            }
        }
    )*};
}

forwarded!(&T, Box<T>, std::rc::Rc<T>, std::sync::Arc<T>);

impl<T: ItemKey> ItemKey for [T] {
    fn item_key(&self) -> SharedString {
        let mut key = String::new();
        for (i, value) in self.iter().enumerate() {
            if i != 0 {
                key.push(',');
            }
            key.push_str(&value.item_key());
        }
        key.into()
    }
}

impl<T: ItemKey, const N: usize> ItemKey for [T; N] {
    fn item_key(&self) -> SharedString {
        self.as_slice().item_key()
    }
}

impl<T: ItemKey> ItemKey for Vec<T> {
    fn item_key(&self) -> SharedString {
        self.as_slice().item_key()
    }
}

/// `None` is `""`, as upstream's `null` and `undefined` are.
impl<T: ItemKey> ItemKey for Option<T> {
    fn item_key(&self) -> SharedString {
        self.as_ref().map(ItemKey::item_key).unwrap_or_default()
    }

    fn is_null_item(&self) -> bool {
        self.as_ref().is_none_or(ItemKey::is_null_item)
    }
}

macro_rules! displayed {
    ($($ty:ty),*) => {$(
        impl ItemKey for $ty {
            fn item_key(&self) -> SharedString {
                self.to_string().into()
            }
        }
    )*};
}

displayed!(
    bool, char, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);

// Match String(number) at the decimal/exponent boundaries. Format at the
// original precision so an f32 key doesn't acquire extra decimal places.
macro_rules! float_key {
    ($($ty:ty),*) => {$(
        impl ItemKey for $ty {
            fn item_key(&self) -> SharedString {
                match *self {
                    0.0 => "0".into(),
                    Self::INFINITY => "Infinity".into(),
                    Self::NEG_INFINITY => "-Infinity".into(),
                    value if value.abs() >= 1e21 => format!("{value:e}").replace('e', "e+").into(),
                    value if value.abs() < 1e-6 => format!("{value:e}").into(),
                    value => value.to_string().into(),
                }
            }
        }
    )*};
}
float_key!(f32, f64);
