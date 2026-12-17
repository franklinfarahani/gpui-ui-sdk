import markdown from "../../../../PORT.md?raw";
import { parseInventory } from "./catalog";

const files = import.meta.glob("../../content/*.mdx");
export const entries = parseInventory(markdown).map((entry) => ({
  ...entry,
  guide:
    entry.slug === "select"
      ? "/"
      : files[`../../content/${entry.slug}.mdx`]
        ? `/${entry.slug}`
        : undefined,
}));
