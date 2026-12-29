// Source files shared by multiple examples. Keep the entry file first in the Code tab.
const shared = new Map<string, string[]>();

function examples(names: string[], ...files: string[]) {
  for (const name of names)
    shared.set(
      name,
      files.map((file) => `examples/demos/${file}.rs`),
    );
}

examples(["guides/reactions", "guides/reactions-keyboard", "guides/reactions-state"], "guides/mod");

function behaviors(names: string[], ...files: string[]) {
  examples(
    names.map((name) => `behaviors/${name}`),
    ...files.map((file) => `behaviors/${file}`),
  );
}

behaviors(
  [
    "area",
    "area-picker",
    "area-color",
    "area-focal",
    "area-effect",
    "move",
    "move-board",
    "move-snap",
    "move-group",
    "move-zoom",
    "move-live",
    "move-seating",
    "move-desktop",
    "resize",
    "resize-dashboard",
    "resize-ratio",
    "resize-windows",
    "resize-draw",
    "resize-slide",
    "resize-region",
  ],
  "manipulation_pads",
);
behaviors(
  [
    "preview-fonts",
    "preview",
    "preview-themes",
    "preview-tabs",
    "preview-wallpaper",
    "preview-filters",
  ],
  "preview_examples",
);
behaviors(
  ["swipe-mail", "swipe-actions", "swipe-full", "swipe-alerts", "swipe-groceries"],
  "swipe_examples",
);
behaviors(
  ["hold-delete", "hold-confirm", "hold-repeat", "hold-cart", "hold-voice"],
  "hold_examples",
);
behaviors(
  ["spans", "spans-calendar", "spans-week", "spans-edit", "spans-roadmap", "spans-video"],
  "span_examples",
);
behaviors(["listbox-commands", "listbox-emoji"], "listbox");
behaviors(
  ["virtualizer-measure", "virtualizer-jump", "virtualizer-horizontal", "virtualizer-find"],
  "virtualizer_examples",
);
behaviors(["virtualizer-contacts"], "virtualizer_names", "spatial_examples");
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
behaviors(["tree-outline", "tree-expand", "tree-paths", "tree-flat"], "tree_list");
behaviors(["tree-check-backup"], "spatial_examples", "tree_list");
examples(
  [
    "core/check-tabs",
    "core/test-inputs",
    "core/check-direction",
    "core/read-parts",
    "core/check-server",
  ],
  "core/test_confirm_button",
);
examples(
  ["core/tree-checkboxes", "behaviors/tree-check-strategies"],
  "behaviors/check_tree",
  "behaviors/tree_list",
);
examples(
  [
    "combobox/async",
    "combobox/animation",
    "combobox/clear",
    "combobox/demo",
    "combobox/disabled",
    "combobox/icons",
    "combobox/rtl",
    "combobox/popup",
    "combobox/positioning",
    "combobox/presentation",
    "combobox/auto-highlight",
    "combobox/chips-overflow",
    "combobox/controlled",
    "combobox/controller",
    "combobox/custom-value",
    "combobox/groups",
    "combobox/object-values",
    "combobox/virtualized",
    "combobox/filter",
    "combobox/highlight",
    "combobox/recent",
  ],
  "combobox/variant",
);
examples(
  ["combobox/custom-items", "combobox/custom-rendering"],
  "combobox/people",
  "combobox/variant",
);
examples(
  [
    "combobox/create",
    "combobox/form",
    "combobox/multiple",
    "combobox/max-selected",
    "combobox/select-all",
  ],
  "combobox/multi",
  "combobox/variant",
);
examples(["combobox/infinite"], "combobox/async", "combobox/variant");

examples(
  [
    "align",
    "autoplay",
    "basic",
    "controlled",
    "controller",
    "default-page",
    "indicators",
    "loop",
    "pages",
    "progress",
    "render",
    "rtl",
    "thumbnails",
    "vertical",
  ].map((name) => `carousel/${name}`),
  "carousel/fixtures",
);

examples(
  [
    "basic",
    "collapsible",
    "complete",
    "controlled",
    "controller",
    "default-layout",
    "disabled",
    "handle",
    "keyboard",
    "persistence",
    "render",
    "rtl",
    "sizes",
    "storage",
    "vertical",
  ].map((name) => `resizable/${name}`),
  "resizable/mod",
);

examples(
  [
    "basic",
    "commit",
    "controlled",
    "controller",
    "disabled",
    "edge",
    "field",
    "form",
    "format",
    "large-step",
    "min-steps",
    "multiple",
    "range",
    "rtl",
    "step",
  ].map((name) => `slider/${name}`),
  "slider/mod",
);

examples(
  [
    "animation",
    "basic",
    "collapsible",
    "controlled",
    "deep-link",
    "disabled",
    "expand-all",
    "find-in-page",
    "keep-mounted",
    "multiple",
    "nested",
    "render",
    "rtl",
    "search",
  ].map((name) => `accordion/${name}`),
  "accordion/mod",
);

examples(
  ["animation", "basic", "controlled", "find-in-page", "keep-mounted", "rtl"].map(
    (name) => `collapsible/${name}`,
  ),
  "collapsible/mod",
);

examples(
  ["basic", "controlled", "disabled", "form", "vertical"].map(
    (name) => `segmented-control/${name}`,
  ),
  "segmented_control/mod",
);

examples(
  [
    "controller",
    "demo",
    "disabled",
    "group",
    "input",
    "link",
    "loop",
    "menu",
    "rtl",
    "select",
    "toggle-group",
    "vertical",
  ].map((name) => `toolbar/${name}`),
  "toolbar/mod",
);

examples(
  ["demo", "details", "feed", "horizontal", "status"].map((name) => `timeline/${name}`),
  "timeline/shared",
);
examples(
  ["network", "trace", "virtualized", "zoom"].map((name) => `waterfall/${name}`),
  "waterfall/shared",
);

examples(
  [
    "demo",
    "inline",
    "auto-highlight",
    "disabled",
    "groups",
    "data",
    "controller",
    "controlled",
    "form",
    "search",
    "async",
    "filter",
    "highlight",
    "recent",
    "open-on-focus",
    "animation",
    "presentation",
    "positioning",
    "clear",
    "icons",
    "custom-rendering",
    "rtl",
  ].map((name) => `autocomplete/${name}`),
  "autocomplete/variant",
  "search_popup",
);

examples(
  [
    "demo",
    "dialog",
    "popover",
    "shortcuts",
    "controlled",
    "controller",
    "data",
    "async",
    "pending",
    "virtualized",
    "filter",
    "highlight",
    "custom-rendering",
    "rtl",
    "pages",
  ].map((name) => `command/${name}`),
  "command/variant",
  "command/icons",
);

export function sharedSources(name: string): readonly string[] {
  const sources = shared.get(name) ?? [];
  return sources.includes("examples/demos/combobox/variant.rs")
    ? [...sources, "examples/demos/search_popup.rs"]
    : sources;
}
