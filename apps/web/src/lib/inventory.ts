import markdown from "../../../../PORT.md?raw";
import { guidePath, parseInventory } from "./catalog";

// Guides live in content/components, content/behaviors or at the root, by inventory group.
const files = import.meta.glob("../../content/**/*.mdx");
export const entries = parseInventory(markdown).map((entry) => {
  const path = guidePath(entry.group, entry.slug);
  return { ...entry, guide: files[`../../content${path}.mdx`] ? path : undefined };
});
