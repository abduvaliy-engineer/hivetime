// Shapes of GET /dashboard/data and the sums the Dashboard draws from them.

export type Piece = {
  user_id: number
  person: string
  project: string
  task: string
  week: 0 | -1
  day: number
  hour: number
  tracked: number
  active: number | null
}

export type SheetRow = {
  user_id: number
  person: string
  project: string
  task: string
  start: string
  stop: string
  seconds: number
}

export type Shot = {
  id: number
  user_id: number
  person: string
  project: string
  task: string
  date: string
  time: string
  percent: number | null
}

export type Data = {
  me: { id: number; email: string; role: "owner" | "member"; organization: string }
  week: string
  today: string
  city: string
  pieces: Piece[]
  timesheet: SheetRow[]
  shots: Shot[]
  my_shots: Shot[]
}

// Null means the session is lost: the server redirects to the login page, and fetch follows it.
export async function readData(res: Response): Promise<Data | null> {
  if (res.redirected) return null
  if (!res.ok) throw new Error(String(res.status))
  return res.json()
}

export const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]

export function hms(seconds: number): string {
  const s = Math.round(seconds)
  return `${Math.floor(s / 3600)}:${String(Math.floor(s / 60) % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`
}

export function hm(seconds: number): string {
  const m = Math.floor(seconds / 60)
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, "0")}`
}

// Linear tasks arrive as "[BR-300: Title](https://linear...", sometimes cut; show only the link text (Q123).
export function taskName(name: string): string {
  const link = /^\[([^\]]+)\]\(/.exec(name)
  return link ? link[1] : name
}

export type Sum = { tracked: number; measured: number; active: number }

export function sum(pieces: Piece[]): Sum {
  const total = { tracked: 0, measured: 0, active: 0 }
  for (const p of pieces) {
    total.tracked += p.tracked
    if (p.active !== null) {
      total.measured += p.tracked
      total.active += p.active
    }
  }
  return total
}

export function activity(s: Sum): number | null {
  return s.measured ? Math.round((100 * s.active) / s.measured) : null
}

export function dayIndex(week: string, today: string): number {
  return Math.round((Date.parse(today) - Date.parse(week)) / 86_400_000)
}

// Five shades for one honeycomb cell (Q130): minutes on ME, people scaled to the busiest hour on ALL.
export function level(value: number, max: number, everyone: boolean): number {
  if (value <= 0) return 0
  if (everyone) return Math.max(1, Math.ceil((4 * value) / Math.max(max, 1)))
  return Math.min(4, Math.ceil(value / 60 / 15))
}

export type Cell = { minutes: number; people: number; tasks: string[] }

export function honeycomb(pieces: Piece[]): Cell[][] {
  const grid: Cell[][] = DAYS.map(() => Array.from({ length: 24 }, () => ({ minutes: 0, people: 0, tasks: [] })))
  const seen = new Set<string>()
  for (const p of pieces) {
    const cell = grid[p.day][p.hour]
    cell.minutes += p.tracked / 60
    const who = `${p.day}-${p.hour}-${p.user_id}`
    if (!seen.has(who)) {
      seen.add(who)
      cell.people += 1
    }
    const task = taskName(p.task)
    if (!cell.tasks.includes(task)) cell.tasks.push(task)
  }
  return grid
}

export type GroupKey = "People" | "Projects" | "Tasks"

export const groupLabel: Record<GroupKey, (p: Piece, city: string) => [string, string]> = {
  People: (p, city) => [p.person, `· ${city}`],
  Projects: (p) => [p.project, ""],
  Tasks: (p) => [taskName(p.task), p.project],
}

export function groups(pieces: Piece[], key: GroupKey, city: string): { name: string; sub: string; pieces: Piece[] }[] {
  const out = new Map<string, { name: string; sub: string; pieces: Piece[] }>()
  for (const p of pieces) {
    const [name, sub] = groupLabel[key](p, city)
    const id = `${name}|${sub}`
    if (!out.has(id)) out.set(id, { name, sub, pieces: [] })
    out.get(id)!.pieces.push(p)
  }
  return [...out.values()].sort((a, b) => sum(b.pieces).tracked - sum(a.pieces).tracked)
}

// The change from last week under a tile (Q115): honey when up, muted when down, a dash when last week is empty.
export function change(now: number, before: number, show: (n: number) => string): { text: string; up: boolean | null } {
  if (!before) return { text: "– no time last week", up: null }
  const d = now - before
  return d >= 0 ? { text: `▲ ${show(d)}`, up: true } : { text: `▼ ${show(-d)}`, up: false }
}

export type TaskRow = { name: string; project: string; seconds: number; lastDay: number }

// My tasks on the ME view (Q161): one row per task tracked, longest first.
export function taskRows(pieces: Piece[]): TaskRow[] {
  const rows = new Map<string, TaskRow>()
  for (const p of pieces) {
    const name = taskName(p.task)
    const id = `${p.project}|${name}`
    const row = rows.get(id) ?? { name, project: p.project, seconds: 0, lastDay: p.day }
    row.seconds += p.tracked
    row.lastDay = Math.max(row.lastDay, p.day)
    rows.set(id, row)
  }
  return [...rows.values()].sort((a, b) => b.seconds - a.seconds)
}

// "Tue, Dec 8, 2026 14:44": the date is read in UTC so the browser's own zone never moves it.
export function stamp(date: string, time: string): string {
  const day = new Date(`${date}T00:00:00Z`).toLocaleDateString("en-US", {
    weekday: "short",
    month: "short",
    day: "numeric",
    year: "numeric",
    timeZone: "UTC",
  })
  return `${day} ${time}`
}

// "Mon, Dec 7 – Sun, Dec 13, 2026", the line under a page title (Q115).
export function weekRange(week: string): string {
  const day = (offset: number, year: boolean) =>
    new Date(Date.parse(week) + offset * 86_400_000).toLocaleDateString(
      "en-US",
      {
        timeZone: "UTC",
        weekday: "short",
        month: "short",
        day: "numeric",
        ...(year ? { year: "numeric" } : {}),
      }
    )
  return `${day(0, false)} – ${day(6, true)}`
}
