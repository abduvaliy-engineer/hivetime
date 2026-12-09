import { expect, test } from "vitest"

import { change, hms, level, stamp, taskName, taskRows, type Piece } from "./dashboard"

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
