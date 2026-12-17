import { getCollection } from "astro:content";
import { loader } from "fumadocs-core/source";
import { toFumadocsSource } from "@fumadocs/astro/source";
import { docsRoute } from "./shared";

export const source = loader(
  toFumadocsSource(await getCollection("docs"), await getCollection("meta")),
  {
    baseUrl: docsRoute,
  },
);
