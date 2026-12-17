import { asMarkdown } from "fumadocs-core/server";
import { rustRevision } from "@/lib/evidence";
import { repository, upstream } from "@/lib/shared";

/** The short hash of the port revision being built, or of the pinned upstream revision. */
export default function Revision({ of }: { of: "port" | "upstream" }) {
  asMarkdown();
  const sha = of === "port" ? rustRevision : upstream.revision;
  const base = of === "port" ? repository : `https://github.com/${upstream.repo}`;
  return (
    <a href={`${base}/tree/${sha}`}>
      <code>{sha.slice(0, 7)}</code>
    </a>
  );
}
