import { createHighlights } from "fumadocs-core/highlight/highlights";
import { toJsx } from "fumadocs-core/utils/hast-to-jsx";
import type { ComponentProps, ReactNode } from "react";
import { codeThemes } from "./code-themes";

// Highlight on the server with the same themes as fenced code blocks.
const highlighter = createHighlights({ themes: codeThemes });
await highlighter.loadLanguage("rust");

export function highlightRust(
  code: string,
  pre: (props: ComponentProps<"pre">) => ReactNode,
): ReactNode {
  return toJsx(highlighter.codeToHast(code, { lang: "rust" }), { components: { pre } });
}
