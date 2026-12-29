// Names, files and commands of the component demos. Pure, so tests and the build share them.

const idPattern = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*\/[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;

/** The file of a demo id such as `select/search-groups`. Throws for any other shape. */
export function demoFile(id: string) {
  if (!idPattern.test(id))
    throw new Error(`Demo name "${id}" must look like component/demo-name, in kebab case`);
  return `examples/demos/${id.replaceAll("-", "_")}.rs`;
}

// Upstream's `min-height` per demo, in rem, from examples/components/select/select.css at the
// pinned revision. Every other Select demo is 20rem.
const minHeights: Record<string, number> = {
  // The GPUI popup stays inside its canvas. Leave room for the results
  // when all thirteen selected timezones wrap onto five lines.
  "combobox/select-all": 31,
  "combobox/disabled": 31,
  "autocomplete/disabled": 31,
  "autocomplete/positioning": 26,
  "behaviors/area-picker": 32,
  "behaviors/area-color": 28,
  "behaviors/area-focal": 27,
  "behaviors/hold-delete": 36,
  "behaviors/hold-cart": 30,
  "behaviors/hold-voice": 27,
  "behaviors/preview-fonts": 26,
  "behaviors/preview-filters": 22,
  "behaviors/preview-wallpaper": 22,
  "behaviors/swipe-mail": 29,
  "behaviors/swipe-groceries": 29,
  "behaviors/swipe-alerts": 23,
  "behaviors/move-board": 27,
  "behaviors/move-zoom": 27,
  "behaviors/move-live": 24,
  "behaviors/move-desktop": 27,
  "behaviors/move-seating": 29,
  "behaviors/resize-dashboard": 27,
  "behaviors/resize-slide": 24,
  "behaviors/resize-region": 22,
  "behaviors/spans-calendar": 26,
  "command/popover": 24,
  "command/filter": 24,
  "combobox/form": 31,
  "select/controlled": 24,
  "select/modal": 24,
  "select/align-item": 24,
  "select/groups": 31,
  "select/scrollable": 31,
  "select/typeahead": 31,
  "select/search-groups": 31,
  "select/searchable": 31,
  "select/async-search": 31,
  "select/virtualized": 31,
  "select/controller": 31,
  "select/disabled": 31,
  "select/form": 31,
  "select/positioning": 30,
  // The native preview has a fixed viewport. Longer feeds and expanded
  // release notes scroll inside it.
  "timeline/demo": 27,
  "timeline/status": 29,
  "timeline/details": 30,
  "timeline/feed": 26,
  "waterfall/trace": 24,
};

/** The height of a demo's frame in pixels. */
export function demoHeight(id: string) {
  return (minHeights[id] ?? 20) * 16;
}

/** The desktop command that runs a demo. */
export function demoCommand(id: string) {
  return `cargo run --locked --example demos -- ${id}`;
}

/** True when the demo source calls `log(...)`, so its page needs a console panel. */
export function logsOutput(source: string) {
  return /(^|[^\w.])log\(/m.test(source.replace(/\/\/.*$/gm, ""));
}

/** `select/search-groups` as `Search groups`. */
export function demoTitle(name: string) {
  const words = name.split("/").pop()!.replaceAll("-", " ");
  return words[0].toUpperCase() + words.slice(1);
}
