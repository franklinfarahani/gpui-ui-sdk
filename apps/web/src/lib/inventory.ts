import markdown from "../../../../PORT.md?raw";
import { guidePath, parseInventory } from "./catalog";

// Only index aliases when the corresponding guide is published.
const files = import.meta.glob("../../content/**/*.mdx");
export const entries = parseInventory(markdown).map((entry) => {
  const path = guidePath(entry.group, entry.slug);
  return {
    ...entry,
    guide: files[`../../content${path}.mdx`] ? path.replace(/\/index$/, "") : undefined,
  };
});
