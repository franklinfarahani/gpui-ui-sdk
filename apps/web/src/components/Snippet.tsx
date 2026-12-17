import { asMarkdown } from "fumadocs-core/server";
import { CodeBlock, Pre } from "fumadocs-ui/components/codeblock";
import { locate } from "@/lib/evidence";
import { highlightRust } from "@/lib/highlight";

/**
 * Shows the Rust source of an item, or of the one line of it that contains `line`,
 * with a link to it at the built revision.
 */
export default function Snippet({
  file,
  item,
  line,
}: {
  file: string;
  item: string;
  line?: string;
}) {
  const markdown = asMarkdown();
  const found = locate(file, item, line);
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
