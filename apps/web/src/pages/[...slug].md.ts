import type { GetStaticPaths, APIRoute } from "astro";
import { source } from "@/lib/source";

export const getStaticPaths = (() =>
  source.getPages().map((page) => ({
    params: { slug: page.slugs.join("/") || "index" },
    props: { page },
  }))) satisfies GetStaticPaths;

export const GET: APIRoute<{ page: ReturnType<typeof source.getPages>[number] }> = async ({
  props: { page },
}) => {
  const content = await page.data.getText("processed");
  return new Response(`# ${page.data.title}\n\n${page.data.description}\n\n${content}`, {
    headers: { "Content-Type": "text/markdown; charset=utf-8" },
  });
};
