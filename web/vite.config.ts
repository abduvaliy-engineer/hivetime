import { resolve } from "node:path"
import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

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
      "/dashboard/data": "http://127.0.0.1:8300",
      "/static": "http://127.0.0.1:8300",
      "/login": "http://127.0.0.1:8300",
      "/logout": "http://127.0.0.1:8300",
    },
  },
})
