import { defineConfig } from "vite";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  root: "desktop",
  base: "./",
  plugins: [tailwindcss()],
  build: {
    target: "safari18",
    outDir: "../../../apps/desktop/dist",
    emptyOutDir: true,
    assetsInlineLimit: 0,
  },
});
