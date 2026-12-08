import { expect, test } from "vitest"

import { change, hms, level, taskName } from "./dashboard"

test("Linear task names show only the link text, even when cut", () => {
  expect(taskName("[BR-300: Attendance dashboard](https://linear.app/x")).toBe("BR-300: Attendance dashboard")
  expect(taskName("reverse engineering")).toBe("reverse engineering")
})

test("honeycomb shades step every 15 minutes on ME and scale to the busiest hour on ALL", () => {
  expect([0, 60, 15 * 60, 16 * 60, 60 * 60].map((s) => level(s, 0, false))).toEqual([0, 1, 1, 2, 4])
  expect([0, 1, 2, 4].map((n) => level(n, 4, true))).toEqual([0, 1, 2, 4])
})

test("change from last week is honey up, muted down, a dash when last week is empty", () => {
  expect(change(5400, 3600, hms)).toEqual({ text: "▲ 0:30:00", up: true })
  expect(change(1, 3, String)).toEqual({ text: "▼ 2", up: false })
  expect(change(9, 0, String).up).toBeNull()
})
