import type { APIRoute } from "astro";
import { createFromSource } from "fumadocs-core/search/server";
import { source } from "@/lib/source";
import { entries } from "@/lib/inventory";
import { aliases } from "@/lib/catalog";

const server = createFromSource(source, {
  async buildIndex({ url, data }) {
    const { headings, contents } = await data.structuredData();
    const pageContents = [...contents];
    for (const entry of entries) {
      if (entry.guide === url) {
        pageContents.push({ heading: undefined, content: aliases(entry).join(" ") });
      }
    }
    return {
      id: url,
      url,
      title: data.title,
      description: data.description,
      structuredData: { headings, contents: pageContents },
    };
  },
});

export const GET: APIRoute = () => server.staticGET();
