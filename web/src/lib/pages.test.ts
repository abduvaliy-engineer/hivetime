import { expect, test } from "vitest"

import { pageAt, pagesFor } from "./pages"

test("the address picks the page, with or without a last slash", () => {
  expect(pageAt("/dashboard")).toBe("Dashboard")
  expect(pageAt("/dashboard/")).toBe("Dashboard")
  expect(pageAt("/dashboard/time")).toBe("Time")
  expect(pageAt("/dashboard/projects")).toBe("Projects")
  expect(pageAt("/dashboard/projects/")).toBe("Projects")
  expect(pageAt("/dashboard/members")).toBe("Members")
})

test("only an Owner sees the Members link", () => {
  expect(pagesFor("owner").map((p) => p.name)).toEqual([
    "Dashboard",
    "Time",
    "Projects",
    "Members",
  ])
  expect(pagesFor("member").map((p) => p.name)).toEqual([
    "Dashboard",
    "Time",
    "Projects",
  ])
})
