import { asMarkdown } from "fumadocs-core/server";
import type { ReactNode } from "react";
import { upstreamUrl } from "@/lib/shared";

/** Links a path in the pinned upstream UI SDK tree. `lines` is a range such as `69-80`. */
export default function Upstream({
  path,
  lines,
  children,
}: {
  path: string;
  lines?: string;
  children?: ReactNode;
}) {
  asMarkdown();
  return <a href={upstreamUrl(path, lines)}>{children ?? <code>{path}</code>}</a>;
}
