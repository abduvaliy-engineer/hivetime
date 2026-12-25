# web

The React web app (Dashboard, Time, Projects and Members pages), built to static files that FastAPI serves at `/dashboard`, `/dashboard/time`, `/dashboard/projects` and `/dashboard/members`.

```sh
npm ci
npm run dev        # http://localhost:5173/dashboard/, API calls go to the server on :8300
npm test           # vitest
npm run build      # web/dist, which the server picks up (or WEB_DIST)
```

Docker builds it inside `server/Dockerfile`, so `docker compose up --build` in `server/` is enough.

Add shadcn/ui pieces with `npx shadcn@latest add <name>`; colors come from `docs/DESIGN.md` in `src/index.css`.
