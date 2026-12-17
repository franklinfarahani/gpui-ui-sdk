// What each change reason means, for the reason tables. `ChangeReason` in
// src/kernel/change.rs names them but its doc comments only repeat the name,
// so the table falls back to these, the pinned UI SDK's wording for the reasons
// Select reports. A doc comment in Rust that says more takes over.
export const reasonMeanings: Record<string, string> = {
  "trigger-press":
    "Click, tap, Enter or Space on the part that opens, closes or toggles. Arrow keys that open the list count too.",
  "item-press": "A member of a collection was chosen.",
  "outside-press": "A press outside the layer.",
  "escape-key": "Escape.",
  "close-press": "A close part was pressed.",
  "focus-out": "Focus left the layer, or Tab moved it out.",
  "window-blur": "The window lost focus.",
  "anchor-hidden": "The element the popup sits beside stopped being laid out.",
  "list-navigation": "Arrow, Home or End keys moved the selection, or typing picked an item.",
  "clear-press": "A clear part was pressed.",
  "input-change": "Typing, pasting or dropping changed a text field's value.",
  reset: "A form reset.",
  restore: "A saved value was read back.",
  back: "Going back, like the Android back button or gesture.",
  swipe: "A swipe gesture: a finger, mouse or pen dragged it.",
  imperative: "A controller or API call.",
};

/** True for a doc comment that only repeats the reason's name. */
export function isPlaceholder(doc: string) {
  return /^The `[\w-]+` reason\.?$/.test(doc);
}
