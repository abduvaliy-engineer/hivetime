// The pages of the web app: their addresses and who sees their links.
import type { Data } from "./dashboard"

type Role = Data["me"]["role"]

export const PAGES = [
  { name: "Dashboard", href: "/dashboard", ownerOnly: false },
  { name: "Time", href: "/dashboard/time", ownerOnly: false },
  { name: "Projects", href: "/dashboard/projects", ownerOnly: false },
  { name: "Members", href: "/dashboard/members", ownerOnly: true },
] as const

export type Page = (typeof PAGES)[number]["name"]

export function pageAt(pathname: string): Page {
  const path = pathname.replace(/\/$/, "")
  return PAGES.find((p) => p.href === path)?.name ?? "Dashboard"
}

export function pagesFor(role: Role) {
  return PAGES.filter((p) => role === "owner" || !p.ownerOnly)
}
