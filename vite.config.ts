import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  root: "frontend",
  plugins: [react()],
  server: {
    host: "127.0.0.1",
    fs: { deny: [".env", ".env.*", "*.{crt,pem}", "**/.git/**", "**/.runtime/**"] },
    proxy: { "/api": "http://127.0.0.1:4317", "/auth": "http://127.0.0.1:4317" },
  },
  build: { outDir: "../dist", emptyOutDir: true },
});
