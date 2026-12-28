import { asMarkdown } from "fumadocs-core/server";
import { CodeBlock, Pre } from "fumadocs-ui/components/codeblock";
import type { CSSProperties, ReactNode } from "react";
import { demoCommand, demoFile, demoHeight, demoTitle, logsOutput } from "@/lib/demos";
import { sharedSources } from "@/lib/demo-sources";
import { exists, locate } from "@/lib/evidence";
import { highlightRust } from "@/lib/highlight";

export interface DemoProps {
  /** The upstream demo name, such as `select/search-groups`. Its Rust file follows from it. */
  name: string;
  /** Upstream's caption, adapted. */
  caption?: string;
  /** Height of the live frame in pixels. Fixed, so nothing shifts when the demo starts. */
  height?: number;
  /** Height below 448 pixels of width, when the demo needs more room there. */
  narrowHeight?: number;
  /** For examples outside `examples/demos`: the Rust file, such as `examples/demos/shared.rs`. */
  file?: string;
  /** For `file`: show one item of it, as `Source` does. */
  item?: string;
  /** For `file`: the desktop command. */
  command?: string;
  /** The frame title. Defaults to the demo name. */
  title?: string;
  /** Shown in place of the frame before it starts and without JavaScript. */
  children?: ReactNode;
}

/**
 * One live demo in a Preview and Code frame. The Rust file is read at build time, so a
 * missing file fails the build. The browser runtime lives in `preview-client.ts`.
 */
export default function Demo({
  name,
  caption,
  height = demoHeight(name),
  narrowHeight,
  file = demoFile(name),
  item,
  command = demoCommand(name),
  title = demoTitle(name),
  children,
}: DemoProps) {
  // The slot fills in when the Rust file lands. A production build refuses an empty one.
  if (!exists(file))
    return asMarkdown() ? (
      caption && <p>{caption}</p>
    ) : (
      <figure className="not-prose my-8 text-sm" data-demo-slot={name}>
        <div
          aria-hidden
          className="rounded-xl border bg-fd-card"
          style={{ height: `${height}px` }}
        />
        {caption && (
          <figcaption className="mt-3 px-1 leading-relaxed text-balance text-fd-muted-foreground">
            {caption}
          </figcaption>
        )}
      </figure>
    );
  const found = locate(file, item);
  const sources = [found, ...sharedSources(name).map((path) => locate(path))];
  if (asMarkdown())
    return (
      <>
        {children}
        {caption && <p>{caption}</p>}
        <p>
          <a href={found.url}>{found.label}</a>. Run it on the desktop with <code>{command}</code>.
        </p>
        {sources.map((source, index) => (
          <div key={source.file}>
            {index > 0 && (
              <p>
                <a href={source.url}>{source.label}</a>
              </p>
            )}
            <pre>
              <code className="language-rust">{source.text}</code>
            </pre>
          </div>
        ))}
      </>
    );
  const id = name.replace(/\W+/g, "-");
  const logs = logsOutput(found.text);
  const style = {
    "--demo-h": `${height}px`,
    ...(narrowHeight ? { "--demo-narrow": `${narrowHeight}px` } : {}),
  } as CSSProperties;
  return (
    <figure
      className="not-prose my-8 text-sm"
      data-demo={name}
      data-title={title}
      data-logs={logs || undefined}
    >
      <div className="@container relative overflow-hidden rounded-xl border bg-fd-card">
        <div className="flex min-h-11 flex-wrap items-center gap-x-2 gap-y-1 border-b px-2 py-1">
          <div role="tablist" aria-label="Example" className="demo-tabs flex gap-1">
            {["preview", "code"].map((tab) => (
              <button
                key={tab}
                type="button"
                role="tab"
                id={`${id}-${tab}-tab`}
                aria-controls={`${id}-${tab}`}
                aria-selected={tab === "preview"}
                tabIndex={tab === "preview" ? 0 : -1}
                data-tab={tab}
                className="cursor-pointer rounded-md px-2.5 py-1 text-fd-muted-foreground hover:text-fd-foreground aria-selected:bg-fd-accent aria-selected:text-fd-accent-foreground"
              >
                {tab === "preview" ? "Preview" : "Code"}
              </button>
            ))}
          </div>
          {sources.length === 1 && (
            <span className="demo-tabs-off font-mono text-xs text-fd-muted-foreground">
              {found.label}
            </span>
          )}
          <span className="ms-auto flex items-center gap-1">
            <button
              type="button"
              data-exit
              aria-keyshortcuts="F6"
              hidden
              className="cursor-pointer rounded-md px-2 py-1 text-fd-muted-foreground hover:text-fd-foreground"
            >
              Exit
            </button>
            <button
              type="button"
              data-reset
              hidden
              className="cursor-pointer rounded-md px-2 py-1 text-fd-muted-foreground hover:text-fd-foreground"
            >
              Reset
            </button>
            <button
              type="button"
              data-copy
              hidden
              className="cursor-pointer rounded-md px-2 py-1 text-fd-muted-foreground hover:text-fd-foreground"
            >
              Copy
            </button>
          </span>
        </div>
        <div
          role="tabpanel"
          id={`${id}-preview`}
          aria-labelledby={`${id}-preview-tab`}
          data-panel="preview"
        >
          <div className="demo-stage relative" style={style} data-stage>
            <div
              data-placeholder
              className="absolute inset-0 flex flex-col items-center justify-center gap-3 overflow-hidden p-4 text-center text-fd-muted-foreground"
            >
              {children}
              <button
                type="button"
                data-start
                hidden
                className="cursor-pointer rounded-md bg-fd-primary px-3 py-1.5 text-fd-primary-foreground"
              >
                Start <span className="sr-only">{title}</span>
              </button>
              <span data-message aria-live="polite" className="max-w-prose"></span>
              <span className="demo-nojs max-w-prose">
                Turn on JavaScript to run this demo. Its Rust source is in the Code tab.
              </span>
            </div>
            <img
              data-snapshot
              hidden
              alt=""
              className="absolute inset-0 size-full object-cover object-left-top"
            />
            <div data-frame className="absolute inset-0 empty:pointer-events-none"></div>
          </div>
          <p data-status className="sr-only" aria-live="polite">
            Rust · WebAssembly
          </p>
          <div data-console-panel hidden={!logs} className="border-t text-xs">
            <div className="border-b px-4 py-1.5 text-fd-muted-foreground">Console</div>
            <div
              role="log"
              aria-label="Console"
              // A scrollable region must be focusable for keyboard readers.
              // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex
              tabIndex={0}
              data-console
              className="h-[6.5rem] overflow-y-auto px-4 py-1 font-mono leading-5"
            ></div>
          </div>
        </div>
        <div
          role="tabpanel"
          id={`${id}-code`}
          aria-labelledby={`${id}-code-tab`}
          data-panel="code"
          className="demo-code"
        >
          {sources.length > 1 && (
            <label
              hidden
              data-source-picker
              className="flex flex-wrap items-center gap-2 border-b px-3 py-2 text-xs text-fd-muted-foreground"
            >
              Rust source file
              <select className="min-w-0 max-w-full rounded-md border bg-fd-card px-2 py-1 font-mono text-fd-foreground">
                {sources.map((source) => (
                  <option key={source.file} value={source.file}>
                    {source.file.split("/").pop()}
                  </option>
                ))}
              </select>
            </label>
          )}
          {sources.map((source, index) => (
            <div key={source.file} data-source={source.file}>
              {/* A module may appear in many examples on the same page. Keep shared files
                  as text so their syntax tokens do not multiply the page's DOM size. */}
              {index > 0 ? (
                <CodeBlock
                  allowCopy={false}
                  className="my-0 rounded-none border-0"
                  viewportProps={{ className: "max-h-[560px]" }}
                >
                  <Pre className="px-4">
                    <code>{source.text}</code>
                  </Pre>
                </CodeBlock>
              ) : (
                highlightRust(source.text, (props) => (
                  <CodeBlock
                    {...props}
                    allowCopy={false}
                    className="my-0 rounded-none border-0"
                    viewportProps={{ className: "max-h-[560px]" }}
                  >
                    <Pre>{props.children}</Pre>
                  </CodeBlock>
                ))
              )}
              <p className="border-t px-3 py-1.5 text-xs wrap-anywhere text-fd-muted-foreground">
                <a href={source.url} className="text-fd-primary hover:underline">
                  <span className="font-mono">{source.label}</span>
                </a>
                {" · Desktop "}
                <code>{command}</code>
              </p>
            </div>
          ))}
        </div>
      </div>
      {caption && (
        <figcaption className="mt-3 px-1 leading-relaxed text-balance text-fd-muted-foreground">
          {caption}
        </figcaption>
      )}
    </figure>
  );
}
