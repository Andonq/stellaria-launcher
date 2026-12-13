import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  base: "/static/",
  publicDir: "public",
  build: {
    outDir: "launcher/ui",
    emptyOutDir: true,
    assetsDir: "chunks",
    sourcemap: false,
  },
  server: {
    port: 5173,
    proxy: {
      "/api": "http://127.0.0.1:18765",
    },
  },
});
