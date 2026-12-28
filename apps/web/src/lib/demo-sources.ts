// Source files shared by multiple examples. Keep the entry file first in the Code tab.
const shared = new Map<string, string[]>();

function examples(names: string[], ...files: string[]) {
  for (const name of names)
    shared.set(
      name,
      files.map((file) => `examples/demos/${file}.rs`),
    );
}

function behaviors(names: string[], ...files: string[]) {
  examples(
    names.map((name) => `behaviors/${name}`),
    ...files.map((file) => `behaviors/${file}`),
  );
}

behaviors(["listbox-commands", "listbox-emoji"], "listbox");
behaviors(
  ["virtualizer-measure", "virtualizer-jump", "virtualizer-horizontal", "virtualizer-find"],
  "virtualizer_examples",
);
behaviors(["virtualizer-contacts"], "virtualizer_names", "spatial_examples");
behaviors(["virtualizer-logs", "virtualizer-frames"], "virtualizer_secondary");
behaviors(["stick-chat"], "stick_stream_examples");
behaviors(
  ["stick-assistant", "stick-build"],
  "stick_stream_examples",
  "stick_stream_examples/data",
);
behaviors(
  ["stick-comments"],
  "stick_stream_examples",
  "stick_stream_examples/data",
  "stick_stream_examples/video",
);
behaviors(
  ["scroll-picker-alarm", "scroll-picker-pages", "scroll-picker-birthday", "scroll-picker-timer"],
  "scroll_picker_examples",
);
behaviors(["tree-explorer"], "spatial_examples");
behaviors(["inline-edit", "inline-edit-files"], "inline_edit_list", "spatial_examples");
behaviors(["inline-edit-fields", "inline-edit-profile"], "inline_edit_examples");
behaviors(["inline-edit-prices"], "editable_grid");
behaviors(
  [
    "tree-outline",
    "tree-expand",
    "tree-paths",
    "tree-flat",
    "tree-replies",
    "tree-check-access",
    "tree-check-strategies",
    "tree-check-backup",
    "tree-check-filters",
  ],
  "tree_collection_examples",
);
examples(["core/tree-checkboxes"], "tree/checkboxes");
examples(["combobox/async"], "combobox/variant");
examples(["combobox/infinite"], "combobox/async", "combobox/variant");

export function sharedSources(name: string): readonly string[] {
  return shared.get(name) ?? [];
}
