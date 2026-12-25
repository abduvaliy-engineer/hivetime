import { useEffect, useState } from "react"

import {
  MyTasks,
  RecentActivity,
  ThisWeek,
  Tiles,
  TeamNow,
  Timesheet,
} from "@/components/dashboard"
import { Shell } from "@/components/shell"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { dayIndex, readData, type Data } from "@/lib/dashboard"

function range(week: string): string {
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

export function App() {
  const [data, setData] = useState<Data | null>(null)
  const [failed, setFailed] = useState(false)
  const [everyone, setEveryone] = useState(true)

  useEffect(() => {
    fetch("/dashboard/data")
      .then(readData)
      .then((body) => {
        if (body) setData(body)
        else window.location.href = "/login"
      })
      .catch(() => setFailed(true))
  }, [])

  if (!data)
    return (
      <main
        className="grid min-h-svh place-items-center text-xs text-muted-foreground"
        aria-busy={!failed}
      >
        {failed
          ? "The Dashboard could not load. Reload the page to try again."
          : "Loading…"}
      </main>
    )

  const owner = data.me.role === "owner"
  const all = owner && everyone
  const pieces = all
    ? data.pieces
    : data.pieces.filter((p) => p.user_id === data.me.id)
  const rows = all
    ? data.timesheet
    : data.timesheet.filter((r) => r.user_id === data.me.id)
  const today = dayIndex(data.week, data.today)

  return (
    <Shell me={data.me} page="Dashboard">
      <header className="flex flex-col gap-1">
        <h1 className="m-0 text-2xl font-semibold">Dashboard</h1>
        <p className="m-0 text-sm text-muted-foreground">{range(data.week)}</p>
        {owner && (
          <Tabs
            className="mt-3"
            value={everyone ? "all" : "me"}
            onValueChange={(v) => setEveryone(v === "all")}
          >
            <TabsList variant="line" aria-label="Whose time">
              <TabsTrigger value="me">ME</TabsTrigger>
              <TabsTrigger value="all">ALL</TabsTrigger>
            </TabsList>
          </Tabs>
        )}
      </header>
      <Tiles pieces={pieces} today={today} />
      <div className="grid gap-4 lg:grid-cols-2">
        <RecentActivity shots={all ? data.shots : data.my_shots} />
        <Timesheet rows={rows} everyone={all} />
      </div>
      <div className="flex flex-wrap items-start gap-4">
        <ThisWeek
          pieces={pieces}
          today={today}
          everyone={all}
          member={!owner}
          city={data.city}
        />
        {all ? <TeamNow /> : <MyTasks pieces={pieces} />}
      </div>
    </Shell>
  )
}
