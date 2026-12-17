import { asMarkdown } from "fumadocs-core/server";
import type { ReactNode } from "react";
import { locate } from "@/lib/evidence";

/**
 * Links an item in this repository at the built revision. `line` narrows the link to one
 * line of the item. Without `item` it links the file. The text defaults to the path and lines.
 */
export default function Source({
  file,
  item,
  line,
  children,
}: {
  file: string;
  item?: string;
  line?: string;
  children?: ReactNode;
}) {
  asMarkdown();
  const found = locate(file, item, line);
  return <a href={found.url}>{children ?? <code>{found.label}</code>}</a>;
}
