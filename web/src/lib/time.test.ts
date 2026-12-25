import { expect, test } from "vitest"

import {
  clock,
  dayGroups,
  daysNote,
  editBody,
  reasonError,
  shiftWeek,
  weekParam,
  type Entry,
} from "./time"

const WEEK = "2026-12-07"
const entry = (
  start: string,
  stop: string,
  days: [string, number][],
  id = 1
): Entry => ({
  id,
  user_id: 2,
  person: "bob@example.com",
  project: "Website",
  task: "Design",
  start,
  stop,
  seconds: (Date.parse(`${stop}Z`) - Date.parse(`${start}Z`)) / 1000,
  activity: null,
  days: days.map(([date, seconds]) => ({ date, seconds })),
})
const plain = entry("2026-12-08T14:00:30", "2026-12-08T15:30:00", [
  ["2026-12-08", 5370],
])
const overnight = entry(
  "2026-12-08T23:30:00",
  "2026-12-09T01:30:00",
  [
    ["2026-12-08", 1800],
    ["2026-12-09", 5400],
  ],
  2
)

test("previous and next move a whole week, over a year's end too", () => {
  expect(shiftWeek(WEEK, -1)).toBe("2026-11-30")
  expect(shiftWeek("2026-12-28", 1)).toBe("2027-01-04")
})

test("only a real date in the address picks a week", () => {
  expect(weekParam("?week=2026-12-07")).toBe("2026-12-07")
  expect(weekParam("")).toBeNull()
  expect(weekParam("?week=soon")).toBeNull()
  expect(weekParam("?week=2026-13-40")).toBeNull()
})

test("a time names its day only when it is not the day it is listed under", () => {
  expect(clock("2026-12-08T14:00:30", "2026-12-08")).toBe("14:00")
  expect(clock("2026-12-09T01:30:00", "2026-12-08")).toBe("Wed, Dec 9 01:30")
})

test("days hold the entries that start on them and count time past midnight on its own day", () => {
  expect(dayGroups([plain, overnight])).toEqual([
    { date: "2026-12-08", seconds: 7170, entries: [plain, overnight] },
    { date: "2026-12-09", seconds: 5400, entries: [] },
  ])
})

test("an entry from last week is listed under Monday", () => {
  const sunday = entry("2026-12-06T23:00:00", "2026-12-07T01:00:00", [
    [WEEK, 3600],
  ])
  expect(dayGroups([sunday])).toEqual([
    { date: WEEK, seconds: 3600, entries: [sunday] },
  ])
})

test("an entry that crosses midnight says where its time counts", () => {
  expect(daysNote(plain)).toBeNull()
  expect(daysNote(overnight)).toBe(
    "Counts 0:30 on Tue, Dec 8 and 1:30 on Wed, Dec 9"
  )
  const intoMonday = entry("2026-12-13T23:00:00", "2026-12-14T01:00:00", [
    ["2026-12-13", 3600],
  ])
  expect(daysNote(intoMonday)).toBe(
    "Counts 1:00 on Sun, Dec 13, the rest in another week"
  )
})

test("an edit sends only the times that changed, so untouched seconds stay", () => {
  const draft = {
    start: "2026-12-08T14:00",
    stop: "2026-12-08T16:00",
    reason: " Forgot ",
  }
  expect(editBody(plain, draft)).toEqual({
    body: { stop: "2026-12-08T16:00", reason: "Forgot" },
  })
  expect(editBody(plain, { ...draft, start: "2026-12-08T13:00" })).toEqual({
    body: {
      start: "2026-12-08T13:00",
      stop: "2026-12-08T16:00",
      reason: "Forgot",
    },
  })
})

test("an edit that cannot be saved names the field to fix", () => {
  const draft = {
    start: "2026-12-08T14:00",
    stop: "2026-12-08T15:30",
    reason: "Forgot",
  }
  expect(editBody(plain, draft)).toEqual({
    field: "start",
    error: "Change the start or the stop first.",
  })
  expect(editBody(plain, { ...draft, start: "" })).toEqual({
    field: "start",
    error: "Enter a date and time.",
  })
  expect(editBody(plain, { ...draft, stop: "" })).toEqual({
    field: "stop",
    error: "Enter a date and time.",
  })
  // The start still holds its 30 seconds, so 14:00 is before it.
  expect(editBody(plain, { ...draft, stop: "2026-12-08T14:00" })).toEqual({
    field: "stop",
    error: "The stop must be after the start.",
  })
  expect(editBody(plain, { ...draft, start: "2026-12-08T15:30" })).toEqual({
    field: "stop",
    error: "The stop must be after the start.",
  })
  expect(
    editBody(plain, { ...draft, stop: "2026-12-08T16:00", reason: " " })
  ).toEqual({ field: "reason", error: "Enter a reason." })
})

test("a reason needs 1 to 500 characters once trimmed, as on the server", () => {
  expect(reasonError("  ")).toBe("Enter a reason.")
  expect(reasonError(` ${"x".repeat(500)} `)).toBeNull()
  expect(reasonError("x".repeat(501))).toBe("Use at most 500 characters.")
})
