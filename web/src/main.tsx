import { StrictMode } from "react"
import { createRoot } from "react-dom/client"

import "./index.css"
import { App } from "./App.tsx"
import { ProjectsPage } from "./components/projects.tsx"
import { isProjectsPage } from "./lib/projects.ts"

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isProjectsPage(window.location.pathname) ? <ProjectsPage /> : <App />}
  </StrictMode>
)
