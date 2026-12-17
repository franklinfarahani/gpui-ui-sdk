import { asMarkdown } from "fumadocs-core/server";
import type { ReactNode } from "react";

type Props = { example: "gallery" | "accordion"; children?: ReactNode };

export default function Preview({ example, children }: Props) {
  if (asMarkdown()) return children ?? "Open the interactive Rust example on the website.";
  return (
    <div className="not-prose my-5 text-sm" data-preview={example}>
      <div className="flex flex-wrap gap-3 items-center mb-3">
        <button
          hidden
          type="button"
          data-run
          className="cursor-pointer rounded-md bg-fd-primary px-3 py-1.5 text-fd-primary-foreground"
        >
          Run live example
        </button>
        <span aria-live="polite" data-status className="text-fd-muted-foreground"></span>
        <button hidden type="button" data-reset className="cursor-pointer ms-auto hover:underline">
          Reset
        </button>
        <button hidden type="button" data-exit className="cursor-pointer hover:underline">
          Exit
        </button>
      </div>
      <div data-frame className="@container"></div>
      <div data-capture>{children}</div>
      <div className="mt-3 flex gap-4 text-fd-primary">
        <a href={`/wasm/${example}.rs.txt`} data-astro-reload className="hover:underline">
          View Rust
        </a>
        {example === "gallery" && (
          <a href="/getting-started/" className="hover:underline">
            Run locally
          </a>
        )}
      </div>
    </div>
  );
}
