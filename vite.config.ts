import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Interface React : racine dans ui/, sortie dans dist/ (utilisée par Tauri et par edt-devserver).
// En développement navigateur, les appels /api sont relayés vers edt-devserver (port 1421).
export default defineConfig({
  root: "ui",
  plugins: [react()],
  clearScreen: false,
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "es2021",
  },
  server: {
    port: 1420,
    strictPort: true,
    proxy: {
      "/api": "http://127.0.0.1:1421",
    },
  },
});
