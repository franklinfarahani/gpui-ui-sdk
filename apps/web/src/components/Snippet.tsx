import { asMarkdown } from "fumadocs-core/server";
import { CodeBlock, Pre } from "fumadocs-ui/components/codeblock";
import { lineUrl, locate, sourceOf } from "@/lib/evidence";
import { highlightRust } from "@/lib/highlight";
import { doctest } from "@/lib/rust-api";

/**
 * Shows the Rust source of an item, or of the one line of it that contains `line`,
 * with a link to it at the built revision. With `doctest` and no `item`, it shows the
 * first code block of the file's `//!` docs, which `cargo test --doc` compiles.
 */
export default function Snippet({
  file,
  item,
  line,
  doctest: fromDocs,
}: {
  file: string;
  item?: string;
  line?: string;
  doctest?: boolean;
}) {
  const markdown = asMarkdown();
  if (!fromDocs && !item) throw new Error(`Snippet of ${file} needs an item or doctest`);
  const found = fromDocs
    ? (() => {
        const block = doctest(sourceOf(file));
        return {
          text: block.text,
          url: lineUrl(file, block.line),
          label: `${file}#L${block.line}`,
        };
      })()
    : locate(file, item, line);
  if (markdown)
    return (
      <>
        <p>
          <a href={found.url}>{found.label}</a>
        </p>
        <pre>
          <code className="language-rust">{found.text}</code>
        </pre>
      </>
    );
  return highlightRust(found.text, (props) => (
    <CodeBlock {...props} title={<a href={found.url}>{found.label}</a>}>
      <Pre>{props.children}</Pre>
    </CodeBlock>
  ));
}
