import { resolve } from "node:path";
import { defineConfig } from "vite";

export default defineConfig({
  publicDir: false,
  build: {
    outDir: "backend-rs/admin_ui",
    emptyOutDir: false,
    sourcemap: false,
    lib: {
      entry: resolve(__dirname, "src/admin/admin.ts"),
      name: "StellariaAdmin",
      formats: ["iife"],
      fileName: () => "admin.js",
    },
  },
});
