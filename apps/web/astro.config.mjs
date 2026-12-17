import { fileURLToPath } from "node:url";
import { defineConfig } from "astro/config";
import fumadocs from "@fumadocs/astro";
import tailwindcss from "@tailwindcss/vite";
import { codeThemes } from "./src/lib/code-themes.ts";
import { allowMissing, missingDemos, missingMessage } from "./src/lib/demo-refs.ts";

// A guide may ask for a demo before its Rust file exists, and the slot fills in when the
// file lands. A production build refuses that, so a page never ships with an empty slot.
const demoFiles = {
  name: "demo-files",
  hooks: {
    "astro:build:start": () => {
      const message = missingMessage(
        missingDemos(
          fileURLToPath(new URL("./content", import.meta.url)),
          fileURLToPath(new URL("../..", import.meta.url)),
        ),
      );
      if (!message) return;
      if (process.env[allowMissing] === "1") console.warn(`${message}\nBuilding anyway.`);
      else throw new Error(message);
    },
  },
};

export default defineConfig({
  output: "static",
  devToolbar: { enabled: false },
  integrations: [
    demoFiles,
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
