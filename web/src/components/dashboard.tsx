import { useState } from "react"
import { CaretDown, CaretRight } from "@phosphor-icons/react"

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
  type GroupKey,
  type Piece,
  type SheetRow,
} from "@/lib/dashboard"

const title = "m-0 text-xs font-bold tracking-[0.06em] text-muted-foreground"
const card = "min-w-0 rounded-xl border bg-card"
const SHADES = ["#ffffff14", "#ffb90240", "#ffb90280", "#ffb902bf", "#ffb902"]

function two(n: number) {
  return String(n).padStart(2, "0")
}

function Empty({ children }: { children: React.ReactNode }) {
  return <p className="m-0 py-6 text-center text-sm text-muted-foreground">{children}</p>
}

function Spark({ values, upTo, label }: { values: (number | null)[]; upTo: number; label: string }) {
  const max = Math.max(1, ...values.map((v) => v ?? 0))
  const pts = values
    .map((v, i) => (i <= upTo && v !== null ? [2 + i * (100 / 6), 36 - (v / max) * 30] : null))
    .filter((p): p is number[] => p !== null)
  const last = pts.at(-1) ?? [2, 36]
  return (
    <svg width="104" height="40" viewBox="0 0 104 40" role="img" aria-label={label} className="shrink-0">
      <line x1="2" y1="36" x2="102" y2="36" stroke="#ffffff21" />
      <polyline
        points={pts.map((p) => p.join(",")).join(" ")}
        fill="none"
        stroke="#ffb902"
        strokeWidth="2"
        strokeLinejoin="round"
        strokeLinecap="round"
      />
      <circle cx={last[0]} cy={last[1]} r="3" fill="#ffb902" />
    </svg>
  )
}

export function Tiles({ pieces, today }: { pieces: Piece[]; today: number }) {
  const now = pieces.filter((p) => p.week === 0)
  const before = pieces.filter((p) => p.week === -1)
  const s = sum(now)
  const b = sum(before)
  const projects = (l: Piece[]) => new Set(l.map((p) => p.project)).size
  const perDay = (f: (l: Piece[]) => number | null) => DAYS.map((_, d) => f(now.filter((p) => p.day === d)))
  const act = activity(s)
  const tiles = [
    {
      label: "WEEKLY ACTIVITY",
      value: act === null ? "–" : `${act}%`,
      change: b.tracked ? change(act ?? 0, activity(b) ?? 0, (n) => `${n}%`) : change(0, 0, String),
      days: perDay((l) => activity(sum(l))),
      show: (v: number | null) => (v === null ? "not measured" : `${v}%`),
    },
    {
      label: "WORKED THIS WEEK",
      value: hms(s.tracked),
      change: change(s.tracked, b.tracked, hms),
      days: perDay((l) => sum(l).tracked),
      show: (v: number | null) => hm(v ?? 0),
    },
    {
      label: "PROJECTS WORKED",
      value: String(projects(now)),
      change: change(projects(now), b.tracked ? projects(before) : 0, String),
      days: perDay((l) => projects(l)),
      show: (v: number | null) => String(v ?? 0),
    },
  ]
  return (
    <div className="grid grid-cols-[repeat(auto-fit,minmax(260px,1fr))] gap-4">
      {tiles.map((t) => (
        <div key={t.label} className={`${card} flex items-end justify-between gap-3 px-[18px] py-4`}>
          <div className="flex min-w-0 flex-col gap-1.5">
            <span className={title}>{t.label}</span>
            <span className="font-mono text-[28px] leading-tight">{t.value}</span>
            <span
              className={`font-mono text-xs ${t.change.up ? "text-primary" : "text-muted-foreground"}`}
              aria-label={
                t.change.up === null
                  ? "No time last week"
                  : `${t.change.up ? "Up" : "Down"} ${t.change.text.slice(2)} from last week`
              }
            >
              {t.change.text}
            </span>
          </div>
          <Spark
            values={t.days}
            upTo={today}
            label={`Per day: ${DAYS.slice(0, today + 1)
              .map((d, i) => `${d} ${t.show(t.days[i])}`)
              .join(", ")}`}
          />
        </div>
      ))}
    </div>
  )
}

export function RecentActivity() {
  // Screenshots come with the desktop app's phase 4 (Q119); until then the card says so.
  return (
    <section aria-labelledby="ra" className={`${card} flex flex-col gap-3.5 p-4 px-[18px]`}>
      <h2 id="ra" className={title}>
        RECENT ACTIVITY
      </h2>
      <Empty>No screenshots yet. They appear here once the desktop app takes them.</Empty>
    </section>
  )
}

export function Timesheet({ rows, everyone }: { rows: SheetRow[]; everyone: boolean }) {
  const showPerson = everyone && new Set(rows.map((r) => r.user_id)).size > 1
  const cell = "px-2 py-2.5 border-b border-white/[0.08] whitespace-nowrap"
  return (
    <section aria-labelledby="ts" className={`${card} flex flex-col gap-1.5 py-4`}>
      <h2 id="ts" className={`${title} px-[18px]`}>
        TIMESHEET
      </h2>
      {rows.length === 0 ? (
        <Empty>No time tracked today.</Empty>
      ) : (
        <div className="scroll-x">
          <table className="w-full border-collapse text-sm">
            <thead>
              <tr className="text-xs text-muted-foreground">
                <th scope="col" className={`${cell} pl-[18px] text-left font-semibold`}>
                  Project
                </th>
                {showPerson && (
                  <th scope="col" className={`${cell} text-left font-semibold`}>
                    Person
                  </th>
                )}
                <th scope="col" className={`${cell} text-right font-semibold`}>
                  Start time
                </th>
                <th scope="col" className={`${cell} text-right font-semibold`}>
                  Stop time
                </th>
                <th scope="col" className={`${cell} text-right pr-[18px] font-semibold`}>
                  Duration
                </th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r, i) => (
                <tr key={i}>
                  <td className={`${cell} pl-[18px] text-left`}>
                    <span className="flex items-center gap-2.5">
                      <span
                        aria-hidden="true"
                        className="grid size-7 shrink-0 place-items-center rounded-full bg-[#262626] text-[13px] font-extrabold text-primary"
                      >
                        {r.project.slice(0, 1).toUpperCase()}
                      </span>
                      <span className="flex min-w-0 flex-col">
                        <span className="font-bold">{r.project}</span>
                        <span className="max-w-40 truncate text-xs text-muted-foreground" title={taskName(r.task)}>
                          {taskName(r.task)}
                        </span>
                      </span>
                    </span>
                  </td>
                  {showPerson && <td className={`${cell} text-left`}>{r.person}</td>}
                  <td className={`${cell} text-right font-mono`}>{r.start}</td>
                  <td className={`${cell} text-right font-mono`}>{r.stop}</td>
                  <td className={`${cell} text-right pr-[18px] font-mono`}>{hms(r.seconds)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <a href="/" className="mt-auto self-center pt-2 text-[13px] font-semibold text-primary hover:text-[#ffc633]">
        View daily timesheet ›
      </a>
    </section>
  )
}

export function TeamNow() {
  // Running timers reach the server with backend PR 6 (Q140); until then nobody shows here.
  return (
    <section aria-labelledby="tn" className={`${card} flex flex-[1_1_240px] flex-col gap-3.5 p-4`}>
      <h2 id="tn" className={title}>
        TEAM NOW
      </h2>
      <Empty>Live timers show here once the desktop app reports them.</Empty>
    </section>
  )
}

function Honeycomb({ pieces, today, everyone, week }: { pieces: Piece[]; today: number; everyone: boolean; week: string }) {
  const grid = honeycomb(pieces)
  const max = Math.max(...grid.flat().map((c) => c.people))
  const nest = "calc((100cqw - 172px) / 24.5 * -0.29 + 3px)"
  return (
    <div className="scroll-x px-[18px]">
      <div className="min-w-[600px]" style={{ containerType: "inline-size" }}>
        <div aria-hidden="true" className="mr-14 mb-1 ml-11 flex gap-[3px]">
          {Array.from({ length: 24 }, (_, h) => (
            <span key={h} className="min-w-0 flex-1 font-mono text-[11px] text-muted-foreground">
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
            <a
              key={d}
              href={`/?start=${week}`}
              aria-label={`${DAYS[d]}: ${
                future
                  ? "not yet"
                  : `${hm(total)} tracked${spans.length ? ", " + spans.map(([a, b]) => `${two(a)}:00 to ${two(b)}:00`).join(", ") : ""}`
              }. Opens the Time page.`}
              className="flex items-center rounded-md text-muted-foreground"
              style={d ? { marginTop: nest } : undefined}
            >
              <span className={`w-11 shrink-0 text-[13px] ${d === today ? "font-bold text-primary" : ""}`}>{DAYS[d]}</span>
              <span className="flex min-w-0 flex-1 gap-[3px]">
                {d % 2 === 1 && <span className="flex-[0.5]" />}
                {row.map((c, h) => {
                  const value = everyone ? c.people : c.minutes * 60
                  const fill = future ? "#ffffff08" : SHADES[level(value, max, everyone)]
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
              <span className="w-14 text-right font-mono text-[13px] text-foreground">{future ? "" : hm(total)}</span>
            </a>
          )
        })}
        <div aria-hidden="true" className="flex items-center gap-1.5 pt-3 pl-11 text-[11px] text-muted-foreground">
          <span className="mr-1">Less</span>
          {SHADES.map((s) => (
            <span key={s} className="hex h-3.5 w-3" style={{ background: s }} />
          ))}
          <span className="ml-1">
            More · {everyone ? "people tracking in the hour" : "minutes tracked in the hour"}, on each person's own clock
          </span>
        </div>
      </div>
    </div>
  )
}

function GroupTable({ pieces, member, city }: { pieces: Piece[]; member: boolean; city: string }) {
  const options: GroupKey[] = member ? ["Projects", "Tasks"] : ["People", "Projects", "Tasks"]
  const [first, setFirst] = useState<GroupKey>(options[0])
  const seconds = options.filter((o) => o !== first)
  const [secondPick, setSecond] = useState<GroupKey>(seconds[0])
  const second = seconds.includes(secondPick) ? secondPick : seconds[0]
  const [open, setOpen] = useState<Record<string, boolean>>({})
  const total = sum(pieces)
  const pct = (n: number | null) => (n === null ? "–" : `${n}%`)
  const select = "rounded-md border bg-background px-2 py-1.5 text-[13px] font-semibold"
  const cell = "px-3 py-2.5 border-b border-white/[0.08] whitespace-nowrap"
  const num = `${cell} text-right font-mono`
  return (
    <>
      <div className="flex flex-wrap items-center gap-2 border-y px-[18px] py-3">
        <label htmlFor="g1" className="text-[13px] text-muted-foreground">
          Group by
        </label>
        <select
          id="g1"
          className={select}
          value={first}
          onChange={(e) => {
            setFirst(e.target.value as GroupKey)
            setOpen({})
          }}
        >
          {options.map((o) => (
            <option key={o}>{o}</option>
          ))}
        </select>
        <label htmlFor="g2" className="text-[13px] text-muted-foreground">
          and
        </label>
        <select id="g2" className={select} value={second} onChange={(e) => setSecond(e.target.value as GroupKey)}>
          {seconds.map((o) => (
            <option key={o}>{o}</option>
          ))}
        </select>
      </div>
      <div className="scroll-x">
        <table className="w-full min-w-[420px] border-collapse text-sm">
          <thead>
            <tr className="text-xs text-muted-foreground">
              <th scope="col" className={`${cell} pl-[18px] text-left font-semibold`}>
                Name
              </th>
              <th scope="col" className={`${cell} text-right font-semibold`}>
                Duration
              </th>
              <th scope="col" className={`${cell} pr-[18px] text-right font-semibold`}>
                Activity
              </th>
            </tr>
          </thead>
          <tbody>
            {groups(pieces, first, city).flatMap((g, i) => {
              const id = `${first}|${g.name}|${g.sub}`
              const isOpen = open[id] ?? i === 0
              const s = sum(g.pieces)
              const rows = [
                <tr key={id}>
                  <td className={`${cell} pl-[18px] text-left`}>
                    <button
                      type="button"
                      aria-expanded={isOpen}
                      onClick={() => setOpen({ ...open, [id]: !isOpen })}
                      className="inline-flex items-center gap-2 font-bold"
                    >
                      {isOpen ? <CaretDown aria-hidden size={12} /> : <CaretRight aria-hidden size={12} />}
                      {g.name} <span className="font-medium text-muted-foreground">{g.sub}</span>
                    </button>
                  </td>
                  <td className={num}>{hms(s.tracked)}</td>
                  <td className={`${num} pr-[18px] text-primary`}>{pct(activity(s))}</td>
                </tr>,
              ]
              if (isOpen)
                for (const c of groups(g.pieces, second, city)) {
                  const cs = sum(c.pieces)
                  rows.push(
                    <tr key={`${id}/${c.name}|${c.sub}`} className="bg-[#141414]">
                      <td className={`${cell} max-w-[460px] truncate pl-[46px] text-left`}>
                        {c.name} <span className="text-muted-foreground">{c.sub}</span>
                      </td>
                      <td className={num}>{hms(cs.tracked)}</td>
                      <td className={`${num} pr-[18px] text-primary`}>{pct(activity(cs))}</td>
                    </tr>
                  )
                }
              return rows
            })}
            <tr>
              <td className={`${cell} border-b-0 pl-[18px] text-left font-bold text-muted-foreground`}>Total</td>
              <td className={`${num} border-b-0 font-bold`}>{hms(total.tracked)}</td>
              <td className={`${num} border-b-0 pr-[18px] text-primary`}>{pct(activity(total))}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </>
  )
}

export function ThisWeek(props: { pieces: Piece[]; today: number; everyone: boolean; member: boolean; city: string; week: string }) {
  const week = props.pieces.filter((p) => p.week === 0)
  return (
    <section aria-labelledby="tw" className={`${card} flex flex-[3_1_640px] flex-col gap-3.5 pt-4`}>
      <h2 id="tw" className={`${title} px-[18px]`}>
        THIS WEEK
      </h2>
      {week.length === 0 ? (
        <Empty>No time tracked yet. People track with the hivetime desktop app.</Empty>
      ) : (
        <>
          <Honeycomb pieces={week} today={props.today} everyone={props.everyone} week={props.week} />
          <GroupTable pieces={week} member={props.member} city={props.city} />
        </>
      )}
    </section>
  )
}
