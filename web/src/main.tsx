import { StrictMode } from "react"
import { createRoot } from "react-dom/client"

import "./index.css"
import { App } from "./App.tsx"
import { MembersPage } from "./components/members.tsx"
import { ProjectsPage } from "./components/projects.tsx"
import { TimePage } from "./components/time.tsx"
import { pageAt } from "./lib/pages.ts"

const PAGE = {
  Dashboard: App,
  Time: TimePage,
  Projects: ProjectsPage,
  Members: MembersPage,
}[pageAt(window.location.pathname)]

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <PAGE />
  </StrictMode>
)
