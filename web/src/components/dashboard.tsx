import { useState } from "react"
import {
  CaretDown,
  CaretRight,
  TrendDown,
  TrendUp,
} from "@phosphor-icons/react"

import { Badge } from "@/components/ui/badge"
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import {
  Table,
  TableBody,
  TableCell,
  TableFooter,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import {
  activity,
  change,
  DAYS,
  groups,
  hm,
  hms,
  honeycomb,
  level,
  sum,
  taskName,
  taskRows,
  type GroupKey,
  type Piece,
  type SheetRow,
  type Shot,
  stamp,
} from "@/lib/dashboard"

const SHADES = ["#ffffff14", "#ffb90240", "#ffb90280", "#ffb902bf", "#ffb902"]
// Table cells line up with the card's own padding on both ends.
const edges =
  "[&_td:first-child]:pl-4 [&_th:first-child]:pl-4 [&_td:last-child]:pr-4 [&_th:last-child]:pr-4"

function two(n: number) {
  return String(n).padStart(2, "0")
}

function Empty({ children }: { children: React.ReactNode }) {
  return (
    <p className="m-0 py-6 text-center text-xs text-muted-foreground">
      {children}
    </p>
  )
}

function Spark({
  values,
  upTo,
  label,
}: {
  values: (number | null)[]
  upTo: number
  label: string
}) {
  const max = Math.max(1, ...values.map((v) => v ?? 0))
  const pts = values
    .map((v, i) =>
      i <= upTo && v !== null ? [(i * 100) / 6, 38 - (v / max) * 34] : null
    )
    .filter((p) => p !== null)
  return (
    <svg
      viewBox="0 0 100 40"
      preserveAspectRatio="none"
      role="img"
      aria-label={label}
      className="h-10 w-full"
    >
      <line
        x1="0"
        y1="39"
        x2="100"
        y2="39"
        stroke="#ffffff21"
        vectorEffect="non-scaling-stroke"
      />
      <polyline
        points={pts.map((p) => p.join(",")).join(" ")}
        fill="none"
        stroke="#ffb902"
        strokeWidth="2"
        strokeLinejoin="round"
        strokeLinecap="round"
        vectorEffect="non-scaling-stroke"
      />
      {/* Round-capped zero-length lines stay round while the chart stretches (Q154). */}
      {pts.map(([x, y]) => (
        <line
          key={x}
          x1={x}
          y1={y}
          x2={x}
          y2={y}
          stroke="#ffb902"
          strokeWidth="6"
          strokeLinecap="round"
          vectorEffect="non-scaling-stroke"
        />
      ))}
    </svg>
  )
}

export function Tiles({ pieces, today }: { pieces: Piece[]; today: number }) {
  const now = pieces.filter((p) => p.week === 0)
  const before = pieces.filter((p) => p.week === -1)
  const s = sum(now)
  const b = sum(before)
  const projects = (l: Piece[]) => new Set(l.map((p) => p.project)).size
  const perDay = (f: (l: Piece[]) => number | null) =>
    DAYS.map((_, d) => f(now.filter((p) => p.day === d)))
  const act = activity(s)
  const tiles = [
    {
      label: "Weekly activity",
      value: act === null ? "–" : `${act}%`,
      change: b.tracked
        ? change(act ?? 0, activity(b) ?? 0, (n) => `${n}%`)
        : change(0, 0, String),
      days: perDay((l) => activity(sum(l))),
      show: (v: number | null) => (v === null ? "not measured" : `${v}%`),
    },
    {
      label: "Worked this week",
      value: hms(s.tracked),
      change: change(s.tracked, b.tracked, hms),
      days: perDay((l) => sum(l).tracked),
      show: (v: number | null) => hm(v ?? 0),
    },
    {
      label: "Projects worked",
      value: String(projects(now)),
      change: change(projects(now), b.tracked ? projects(before) : 0, String),
      days: perDay((l) => projects(l)),
      show: (v: number | null) => String(v ?? 0),
    },
  ]
  return (
    <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
      {tiles.map((t) => (
        <Card key={t.label}>
          <CardHeader>
            <CardDescription>{t.label}</CardDescription>
            <CardTitle className="font-mono text-2xl font-normal tabular-nums">
              {t.value}
            </CardTitle>
            {/* Nothing to compare with when last week is empty (Q155). */}
            {t.change.up !== null && (
              <CardAction>
                {
                  <Badge
                    variant="outline"
                    className={
                      t.change.up ? "text-primary" : "text-muted-foreground"
                    }
                    aria-label={`${t.change.up ? "Up" : "Down"} ${t.change.text.slice(2)} from last week`}
                  >
                    {t.change.up ? (
                      <TrendUp data-icon="inline-start" />
                    ) : (
                      <TrendDown data-icon="inline-start" />
                    )}
                    {t.change.text.slice(2)}
                  </Badge>
                }
              </CardAction>
            )}
          </CardHeader>
          <CardContent>
            <Spark
              values={t.days}
              upTo={today}
              label={`Per day: ${DAYS.slice(0, today + 1)
                .map((d, i) => `${d} ${t.show(t.days[i])}`)
                .join(", ")}`}
            />
          </CardContent>
        </Card>
      ))}
    </div>
  )
}

export function RecentActivity({ shots }: { shots: Shot[] }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>Recent activity</CardTitle>
        <CardDescription>
          The latest screenshots from the desktop app
        </CardDescription>
      </CardHeader>
      <CardContent>
        {shots.length === 0 ? (
          <Empty>
            No screenshots yet. They appear here once the desktop app takes
            them.
          </Empty>
        ) : (
          <ul className="m-0 grid list-none grid-cols-2 gap-3 p-0 sm:grid-cols-3">
            {shots.map((s) => (
              <li key={s.id}>
                <a
                  href={`/dashboard/screenshots/${s.id}/image`}
                  target="_blank"
                  rel="noopener"
                  aria-label={`Screenshot ${s.time}, ${s.person}, ${taskName(s.task)}, activity ${s.percent === null ? "not measured" : `${s.percent}%`}`}
                  className="group/shot @container relative block aspect-[16/10] overflow-hidden rounded-md border bg-muted outline-none focus-visible:ring-2 focus-visible:ring-primary"
                >
                  <img
                    src={`/dashboard/screenshots/${s.id}/image`}
                    alt=""
                    loading="lazy"
                    className="size-full object-cover"
                  />
                  {/* Dim with the pill and stamp on hover and keyboard focus (Q125). */}
                  <span className="absolute inset-0 flex flex-col items-center justify-center bg-[#111111b3] opacity-0 transition-opacity duration-150 group-hover/shot:opacity-100 group-focus-visible/shot:opacity-100 motion-reduce:transition-none">
                    <span className="rounded-full bg-background px-2.5 py-1 text-xs">
                      View screen
                    </span>
                    <span className="absolute bottom-1.5 hidden font-mono text-[11px] whitespace-nowrap text-white @min-[11rem]:block">
                      {stamp(s.date, s.time)}
                    </span>
                  </span>
                  <Badge className="absolute top-1.5 right-1.5 font-mono">
                    {s.percent === null ? "–" : `${s.percent}%`}
                  </Badge>
                </a>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  )
}

export function Timesheet({
  rows,
  everyone,
}: {
  rows: SheetRow[]
  everyone: boolean
}) {
  const showPerson = everyone && new Set(rows.map((r) => r.user_id)).size > 1
  return (
    <Card>
      <CardHeader>
        <CardTitle>Timesheet</CardTitle>
        <CardDescription>Today's latest entries</CardDescription>
      </CardHeader>
      <CardContent className="px-0">
        {rows.length === 0 ? (
          <Empty>No time tracked today.</Empty>
        ) : (
          <Table className={edges}>
            <TableHeader>
              <TableRow>
                <TableHead>Project</TableHead>
                {showPerson && <TableHead>Person</TableHead>}
                <TableHead className="text-right">Start</TableHead>
                <TableHead className="text-right">Stop</TableHead>
                <TableHead className="text-right">Duration</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((r, i) => (
                <TableRow key={i}>
                  <TableCell>
                    <span className="flex items-center gap-2.5">
                      <span
                        aria-hidden="true"
                        className="grid size-7 shrink-0 place-items-center rounded-md bg-muted font-bold text-primary"
                      >
                        {r.project.slice(0, 1).toUpperCase()}
                      </span>
                      <span className="flex min-w-0 flex-col">
                        <span className="font-medium">{r.project}</span>
                        <span
                          className="max-w-40 truncate text-muted-foreground"
                          title={taskName(r.task)}
                        >
                          {taskName(r.task)}
                        </span>
                      </span>
                    </span>
                  </TableCell>
                  {showPerson && <TableCell>{r.person}</TableCell>}
                  <TableCell className="text-right font-mono">
                    {r.start}
                  </TableCell>
                  <TableCell className="text-right font-mono">
                    {r.stop}
                  </TableCell>
                  <TableCell className="text-right font-mono">
                    {hms(r.seconds)}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </CardContent>
    </Card>
  )
}

export function TeamNow() {
  // Running timers reach the server with backend PR 6 (Q140); until then nobody shows here.
  return (
    <Card className="flex-[1_1_240px]">
      <CardHeader>
        <CardTitle>Team now</CardTitle>
        <CardDescription>Who is tracking right now</CardDescription>
      </CardHeader>
      <CardContent>
        <Empty>Live timers show here once the desktop app reports them.</Empty>
      </CardContent>
    </Card>
  )
}

export function MyTasks({ pieces }: { pieces: Piece[] }) {
  const rows = taskRows(pieces.filter((p) => p.week === 0))
  return (
    <Card className="flex-[1_1_240px]">
      <CardHeader>
        <CardTitle>My tasks</CardTitle>
        <CardDescription>What you worked on this week</CardDescription>
      </CardHeader>
      <CardContent className="px-0">
        {rows.length === 0 ? (
          <Empty>No tasks tracked this week.</Empty>
        ) : (
          <ul className="m-0 flex list-none flex-col p-0">
            {rows.map((r) => (
              <li
                key={`${r.project}|${r.name}`}
                className="flex items-center justify-between gap-3 border-b px-4 py-2.5 last:border-b-0"
              >
                <span className="flex min-w-0 flex-col">
                  <span className="truncate font-medium" title={r.name}>
                    {r.name}
                  </span>
                  <span className="text-muted-foreground">
                    {r.project} · last {DAYS[r.lastDay]}
                  </span>
                </span>
                <span className="font-mono">{hms(r.seconds)}</span>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  )
}

function Honeycomb({
  pieces,
  today,
  everyone,
}: {
  pieces: Piece[]
  today: number
  everyone: boolean
}) {
  const grid = honeycomb(pieces)
  const max = Math.max(...grid.flat().map((c) => c.people))
  const nest = "calc((100cqw - 172px) / 24.5 * -0.29 + 3px)"
  return (
    <div className="overflow-x-auto px-4">
      {/* About 28px per hexagon at most, so the week stays compact on wide screens (Q163). */}
      <div
        className="max-w-[860px] min-w-[600px]"
        style={{ containerType: "inline-size" }}
      >
        <div aria-hidden="true" className="mr-14 mb-1 ml-11 flex gap-[3px]">
          {Array.from({ length: 24 }, (_, h) => (
            <span
              key={h}
              className="min-w-0 flex-1 font-mono text-[10px] text-muted-foreground"
            >
              {h % 4 ? "" : two(h)}
            </span>
          ))}
          <span className="flex-[0.5]" />
        </div>
        {grid.map((row, d) => {
          const total = sum(pieces.filter((p) => p.day === d)).tracked
          const spans: [number, number][] = []
          row.forEach((c, h) => {
            if (!c.minutes) return
            const last = spans.at(-1)
            if (last && last[1] === h) last[1] = h + 1
            else spans.push([h, h + 1])
          })
          const future = d > today
          return (
            <div
              key={d}
              role="group"
              aria-label={`${DAYS[d]}: ${
                future
                  ? "not yet"
                  : `${hm(total)} tracked${spans.length ? ", " + spans.map(([a, b]) => `${two(a)}:00 to ${two(b)}:00`).join(", ") : ""}`
              }`}
              className="flex items-center text-muted-foreground"
              style={d ? { marginTop: nest } : undefined}
            >
              <span
                className={`w-11 shrink-0 text-xs ${d === today ? "font-semibold text-primary" : ""}`}
              >
                {DAYS[d]}
              </span>
              <span className="flex min-w-0 flex-1 gap-[3px]">
                {d % 2 === 1 && <span className="flex-[0.5]" />}
                {row.map((c, h) => {
                  const value = everyone ? c.people : c.minutes * 60
                  const fill = future
                    ? "#ffffff08"
                    : SHADES[level(value, max, everyone)]
                  const what = c.minutes
                    ? everyone
                      ? `${c.people} ${c.people === 1 ? "person" : "people"} · ${Math.round(c.minutes)} min`
                      : `${Math.round(c.minutes)} min · ${c.tasks.join(", ")}`
                    : future
                      ? "not yet"
                      : "nothing tracked"
                  return (
                    <span
                      key={h}
                      className="hex aspect-[24/28] min-w-0 flex-1"
                      style={{ background: fill }}
                      title={`${DAYS[d]} ${two(h)}:00 to ${two(h + 1)}:00 · ${what}`}
                    />
                  )
                })}
                {d % 2 === 0 && <span className="flex-[0.5]" />}
              </span>
              <span className="w-14 text-right font-mono text-xs text-foreground">
                {future ? "" : hm(total)}
              </span>
            </div>
          )
        })}
        <div
          aria-hidden="true"
          className="flex items-center gap-1.5 pt-3 pl-11 text-[10px] text-muted-foreground"
        >
          <span className="mr-1">Less</span>
          {SHADES.map((s) => (
            <span key={s} className="hex h-3.5 w-3" style={{ background: s }} />
          ))}
          <span className="ml-1">
            More ·{" "}
            {everyone
              ? "people tracking in the hour"
              : "minutes tracked in the hour"}
            , on each person's own clock
          </span>
        </div>
      </div>
    </div>
  )
}

function GroupSelect(props: {
  label: string
  value: GroupKey
  options: GroupKey[]
  onChange: (v: GroupKey) => void
}) {
  return (
    <Select
      value={props.value}
      onValueChange={(v) => v && props.onChange(v as GroupKey)}
    >
      <SelectTrigger aria-label={props.label} className="min-w-28">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {props.options.map((o) => (
          <SelectItem key={o} value={o}>
            {o}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}

function GroupTable({
  pieces,
  member,
  city,
}: {
  pieces: Piece[]
  member: boolean
  city: string
}) {
  const options: GroupKey[] = member
    ? ["Projects", "Tasks"]
    : ["People", "Projects", "Tasks"]
  const [first, setFirst] = useState<GroupKey>(options[0])
  const seconds = options.filter((o) => o !== first)
  const [secondPick, setSecond] = useState<GroupKey>(seconds[0])
  const second = seconds.includes(secondPick) ? secondPick : seconds[0]
  const [open, setOpen] = useState<Record<string, boolean>>({})
  const total = sum(pieces)
  const pct = (n: number | null) => (n === null ? "–" : `${n}%`)
  return (
    <>
      <div className="flex flex-wrap items-center gap-2 border-t px-4 pt-4 text-xs text-muted-foreground">
        Group by
        <GroupSelect
          label="Group by"
          value={first}
          options={options}
          onChange={(v) => {
            setFirst(v)
            setOpen({})
          }}
        />
        and
        <GroupSelect
          label="Then by"
          value={second}
          options={seconds}
          onChange={setSecond}
        />
      </div>
      <Table className={`min-w-[420px] ${edges}`}>
        <TableHeader>
          <TableRow>
            <TableHead>Name</TableHead>
            <TableHead className="text-right">Duration</TableHead>
            <TableHead className="text-right">Activity</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {groups(pieces, first, city).flatMap((g, i) => {
            const id = `${first}|${g.name}|${g.sub}`
            const isOpen = open[id] ?? i === 0
            const s = sum(g.pieces)
            const rows = [
              <TableRow key={id}>
                <TableCell>
                  <button
                    type="button"
                    aria-expanded={isOpen}
                    onClick={() => setOpen({ ...open, [id]: !isOpen })}
                    className="inline-flex items-center gap-2 rounded-sm font-medium"
                  >
                    {isOpen ? (
                      <CaretDown aria-hidden size={12} />
                    ) : (
                      <CaretRight aria-hidden size={12} />
                    )}
                    {g.name}{" "}
                    <span className="font-normal text-muted-foreground">
                      {g.sub}
                    </span>
                  </button>
                </TableCell>
                <TableCell className="text-right font-mono">
                  {hms(s.tracked)}
                </TableCell>
                <TableCell className="text-right font-mono text-primary">
                  {pct(activity(s))}
                </TableCell>
              </TableRow>,
            ]
            if (isOpen)
              for (const c of groups(g.pieces, second, city)) {
                const cs = sum(c.pieces)
                rows.push(
                  <TableRow
                    key={`${id}/${c.name}|${c.sub}`}
                    className="bg-muted/30"
                  >
                    <TableCell className="max-w-[460px] truncate pl-10!">
                      {c.name}{" "}
                      <span className="text-muted-foreground">{c.sub}</span>
                    </TableCell>
                    <TableCell className="text-right font-mono">
                      {hms(cs.tracked)}
                    </TableCell>
                    <TableCell className="text-right font-mono text-primary">
                      {pct(activity(cs))}
                    </TableCell>
                  </TableRow>
                )
              }
            return rows
          })}
        </TableBody>
        <TableFooter>
          <TableRow>
            <TableCell>Total</TableCell>
            <TableCell className="text-right font-mono">
              {hms(total.tracked)}
            </TableCell>
            <TableCell className="text-right font-mono text-primary">
              {pct(activity(total))}
            </TableCell>
          </TableRow>
        </TableFooter>
      </Table>
    </>
  )
}

export function ThisWeek(props: {
  pieces: Piece[]
  today: number
  everyone: boolean
  member: boolean
  city: string
}) {
  const week = props.pieces.filter((p) => p.week === 0)
  return (
    <Card className="flex-[3_1_640px] pb-0">
      <CardHeader>
        <CardTitle>This week</CardTitle>
        <CardDescription>Every tracked hour, Monday to Sunday</CardDescription>
      </CardHeader>
      {week.length === 0 ? (
        <CardContent>
          <Empty>
            No time tracked yet. People track with the hivetime desktop app.
          </Empty>
        </CardContent>
      ) : (
        <>
          <Honeycomb
            pieces={week}
            today={props.today}
            everyone={props.everyone}
          />
          <GroupTable pieces={week} member={props.member} city={props.city} />
        </>
      )}
    </Card>
  )
}
