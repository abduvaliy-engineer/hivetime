// Shapes of GET /dashboard/data/time and the rules of the Time page.
// Times are the entries' own clock without a zone, as the server sends them; the browser's zone is never used.
import { hm, type Data } from "./dashboard"

export type Entry = {
  id: number
  user_id: number
  person: string
  project: string
  task: string
  start: string
  stop: string
  seconds: number
  activity: number | null
  days: { date: string; seconds: number }[]
}

export type Change = {
  id: number
  user_id: number
  person: string
  changed_by: string
  project: string
  task: string
  action: "edit" | "delete"
  changed_at: string
  old_start: string
  old_stop: string
  new_start: string | null
  new_stop: string | null
  reason: string
}

export type TimeData = {
  me: Data["me"]
  week: string
  today: string
  city: string
  people: { id: number; name: string }[]
  entries: Entry[]
  changes: Change[]
}

export function shiftWeek(week: string, weeks: number): string {
  return new Date(Date.parse(week) + weeks * 7 * 86_400_000)
    .toISOString()
    .slice(0, 10)
}

export function weekParam(search: string): string | null {
  const week = new URLSearchParams(search).get("week") ?? ""
  return /^\d{4}-\d{2}-\d{2}$/.test(week) && !Number.isNaN(Date.parse(week))
    ? week
    : null
}

// Read in UTC so the browser's own zone never moves the day.
export function dayName(date: string): string {
  return new Date(`${date}T00:00:00Z`).toLocaleDateString("en-US", {
    weekday: "short",
    month: "short",
    day: "numeric",
    timeZone: "UTC",
  })
}

export function clock(moment: string, listedUnder?: string): string {
  const [date, time] = moment.split("T")
  const short = time.slice(0, 5)
  return date === listedUnder ? short : `${dayName(date)} ${short}`
}

export type DayGroup = { date: string; seconds: number; entries: Entry[] }

// Each entry once, under its first day in the week; hours on the day they were tracked, as on the Dashboard (Q90).
export function dayGroups(entries: Entry[]): DayGroup[] {
  const groups = new Map<string, DayGroup>()
  for (const entry of entries)
    entry.days.forEach(({ date, seconds }, i) => {
      const group = groups.get(date) ?? { date, seconds: 0, entries: [] }
      group.seconds += seconds
      if (i === 0) group.entries.push(entry)
      groups.set(date, group)
    })
  return [...groups.values()].sort((a, b) => a.date.localeCompare(b.date))
}

export function daysNote(entry: Entry): string | null {
  const here = entry.days.reduce((sum, d) => sum + d.seconds, 0)
  // Each day is rounded on its own, so a second or two of difference is not another week.
  const elsewhere = entry.seconds - here > entry.days.length
  if (entry.days.length < 2 && !elsewhere) return null
  const days = entry.days
    .map((d) => `${hm(d.seconds)} on ${dayName(d.date)}`)
    .join(" and ")
  return `Counts ${days}${elsewhere ? ", the rest in another week" : ""}`
}

export function reasonError(reason: string): string | null {
  const length = [...reason.trim()].length
  if (length === 0) return "Enter a reason."
  return length > 500 ? "Use at most 500 characters." : null
}

// What a datetime-local input shows for a time.
export const toInput = (moment: string) => moment.slice(0, 16)

export type Draft = { start: string; stop: string; reason: string }
export type EditBody = { start?: string; stop?: string; reason: string }

// The server's own rules, checked first. Only changed times are sent, because the inputs show no seconds.
export function editBody(
  entry: Entry,
  draft: Draft
): { body: EditBody } | { field: keyof Draft; error: string } {
  if (!draft.start) return { field: "start", error: "Enter a date and time." }
  if (!draft.stop) return { field: "stop", error: "Enter a date and time." }
  const start = draft.start !== toInput(entry.start) ? draft.start : undefined
  const stop = draft.stop !== toInput(entry.stop) ? draft.stop : undefined
  if (!start && !stop)
    return { field: "start", error: "Change the start or the stop first." }
  const full = (moment: string) => moment.padEnd(19, ":00")
  if (full(stop ?? entry.stop) <= full(start ?? entry.start))
    return { field: "stop", error: "The stop must be after the start." }
  const problem = reasonError(draft.reason)
  if (problem) return { field: "reason", error: problem }
  return {
    body: {
      ...(start && { start }),
      ...(stop && { stop }),
      reason: draft.reason.trim(),
    },
  }
}
