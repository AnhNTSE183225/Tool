import http from "node:http";
import { defineConfig } from "vite";
import solidPlugin from "vite-plugin-solid";

const keepAliveAgent = new http.Agent({
  keepAlive: true,
  maxSockets: Infinity,
  maxFreeSockets: 64,
  timeout: 30000,
});

const apiTarget = process.env.VITE_API_TARGET || "http://127.0.0.1:8001";

export default defineConfig({
  plugins: [solidPlugin()],
  server: {
    host: true,
    port: 5180,
    allowedHosts: true,
    proxy: {
      "/api": {
        target: apiTarget,
        changeOrigin: true,
        agent: keepAliveAgent,
      },
    },
  },
  preview: {
    host: true,
    port: 5180,
    allowedHosts: true,
    proxy: {
      "/api": {
        target: apiTarget,
        changeOrigin: true,
        agent: keepAliveAgent,
      },
    },
  },
  optimizeDeps: {
    include: ["lucide-solid", "@solidjs/router", "solid-transition-group"],
  },
  build: {
    target: "esnext",
    outDir: "dist",
    emptyOutDir: true,
    cssCodeSplit: true,
    minify: "esbuild",
  },
});
