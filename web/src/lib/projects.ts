// Shapes of GET /dashboard/data/projects, the writes behind the Projects page and how their answers update it.
import type { Data } from "./dashboard"

export type Task = {
  id: number
  project_id: number
  name: string
  archived: boolean
}

export type Project = {
  id: number
  name: string
  archived: boolean
  tasks: Task[]
}

export type ProjectsData = { me: Data["me"]; projects: Project[] }

export function isProjectsPage(pathname: string): boolean {
  return pathname.replace(/\/$/, "") === "/dashboard/projects"
}

// The server's own rule, checked first so the message shows without a round trip.
export function nameError(name: string): string | null {
  const length = [...name.trim()].length
  if (length === 0) return "Enter a name."
  return length > 100 ? "Use at most 100 characters." : null
}

export function split<T extends { archived: boolean }>(
  rows: T[]
): { open: T[]; archived: T[] } {
  return {
    open: rows.filter((r) => !r.archived),
    archived: rows.filter((r) => r.archived),
  }
}

function put<T extends { id: number }>(rows: T[], saved: T): T[] {
  return rows.some((r) => r.id === saved.id)
    ? rows.map((r) => (r.id === saved.id ? saved : r))
    : [...rows, saved]
}

export function withProject(projects: Project[], saved: Project): Project[] {
  return put(projects, saved)
}

export function withTask(projects: Project[], saved: Task): Project[] {
  return projects.map((p) =>
    p.id === saved.project_id ? { ...p, tasks: put(p.tasks, saved) } : p
  )
}

const FAILED = "Could not save. Try again."

export async function request<T>(
  method: "GET" | "POST" | "PATCH",
  path: string,
  body?: object
): Promise<T> {
  const res = await fetch(`/dashboard/data/${path}`, {
    method,
    ...(body && {
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),
  }).catch(() => {
    throw new Error(FAILED)
  })
  // A lost session ends on the login page, which comes back as HTML.
  if (res.redirected) {
    window.location.href = "/login"
    throw new Error("Log in again.")
  }
  const answer = await res.json().catch(() => null)
  if (!res.ok || answer === null)
    throw new Error(typeof answer?.detail === "string" ? answer.detail : FAILED)
  return answer as T
}
