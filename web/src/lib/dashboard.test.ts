import { describe, expect, test } from "vitest"

import {
  change,
  hms,
  level,
  readData,
  stamp,
  taskName,
  taskRows,
  type Piece,
} from "./dashboard"

describe("reading /dashboard/data", () => {
  test("a redirect to the login page means the session is lost", async () => {
    const page = new Response("<html></html>", {
      headers: { "content-type": "text/html" },
    })
    // Only fetch sets redirected, so a hand-made Response needs it defined.
    Object.defineProperty(page, "redirected", { value: true })

    expect(await readData(page)).toBeNull()
  })

  test("a 500 with a text body is an error, not a lost session", async () => {
    const crash = new Response("Internal Server Error", { status: 500 })

    await expect(readData(crash)).rejects.toThrow("500")
  })

  test("a 200 gives the JSON body", async () => {
    const body = { week: "2026-12-07", today: "2026-12-08" }

    expect(await readData(Response.json(body))).toEqual(body)
  })
})

test("Linear task names show only the link text, even when cut", () => {
  expect(taskName("[BR-300: Attendance dashboard](https://linear.app/x")).toBe(
    "BR-300: Attendance dashboard"
  )
  expect(taskName("reverse engineering")).toBe("reverse engineering")
})

test("honeycomb shades step every 15 minutes on ME and scale to the busiest hour on ALL", () => {
  expect(
    [0, 60, 15 * 60, 16 * 60, 60 * 60].map((s) => level(s, 0, false))
  ).toEqual([0, 1, 1, 2, 4])
  expect([0, 1, 2, 4].map((n) => level(n, 4, true))).toEqual([0, 1, 2, 4])
})

test("change from last week is honey up, muted down, a dash when last week is empty", () => {
  expect(change(5400, 3600, hms)).toEqual({ text: "▲ 0:30:00", up: true })
  expect(change(1, 3, String)).toEqual({ text: "▼ 2", up: false })
  expect(change(9, 0, String).up).toBeNull()
})

test("My tasks lists each task once, longest first, with the last day it was tracked (Q161)", () => {
  const piece = (task: string, day: number, tracked: number): Piece => ({
    user_id: 1,
    person: "a",
    project: "bRide",
    task,
    week: 0,
    day,
    hour: 9,
    tracked,
    active: null,
  })
  const rows = taskRows([
    piece("[BR-300: Accuracy page](https://linear.app/x", 1, 600),
    piece("reverse engineering", 1, 1200),
    piece("[BR-300: Accuracy page](https://linear.app/x", 2, 900),
  ])
  expect(rows).toEqual([
    {
      name: "BR-300: Accuracy page",
      project: "bRide",
      seconds: 1500,
      lastDay: 2,
    },
    {
      name: "reverse engineering",
      project: "bRide",
      seconds: 1200,
      lastDay: 1,
    },
  ])
})

test("a screenshot's stamp names its day and time on the tracker's clock (Q119)", () => {
  expect(stamp("2026-12-08", "14:44")).toBe("Tue, Dec 8, 2026 14:44")
})
