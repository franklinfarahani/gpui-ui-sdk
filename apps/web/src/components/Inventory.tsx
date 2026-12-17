import { asMarkdown } from "fumadocs-core/server";
import { entries } from "@/lib/inventory";
import { repository } from "@/lib/shared";

export default function Inventory({ group }: { group: string }) {
  const rows = entries.filter((item) => item.group === group);
  if (asMarkdown()) return rows.map((item) => `- ${item.slug} → ${item.symbol}`).join("\n");
  return (
    <div className="overflow-x-auto">
      <table>
        <thead>
          <tr>
            <th>UI SDK</th>
            <th>Rust API</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((item) => (
            <tr key={item.slug} id={item.slug} className="scroll-mt-24 target:bg-fd-accent">
              <th scope="row">{item.guide ? <a href={item.guide}>{item.slug}</a> : item.slug}</th>
              <td className="font-mono">
                <a href={`${repository}/blob/main/PORT.md#L${item.line}`}>{item.symbol}</a>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
