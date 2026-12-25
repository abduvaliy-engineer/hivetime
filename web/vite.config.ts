import { resolve } from "node:path"
import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

// changeOrigin off keeps the browser's Host, which the server's Origin check compares with.
const api = { target: "http://127.0.0.1:8300", changeOrigin: false }

// FastAPI serves the build under /dashboard; in `npm run dev` everything else goes to the local server.
export default defineConfig({
  base: "/dashboard/",
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": resolve(import.meta.dirname, "./src"),
    },
  },
  server: {
    proxy: {
      "/dashboard/data": api,
      "/static": api,
      "/login": api,
      "/logout": api,
    },
  },
})
