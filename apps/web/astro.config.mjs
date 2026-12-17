import { defineConfig } from "astro/config";
import fumadocs from "@fumadocs/astro";
import tailwindcss from "@tailwindcss/vite";
import { codeThemes } from "./src/lib/code-themes.ts";

export default defineConfig({
  output: "static",
  devToolbar: { enabled: false },
  integrations: [
    fumadocs({
      components: "./src/components/mdx.tsx",
      collections: { docs: { dir: "content" } },
      rehypeCodeOptions: { themes: codeThemes },
    }),
  ],
  vite: {
    plugins: [tailwindcss()],
    server: { fs: { allow: [".", "../../assets"] } },
  },
});
