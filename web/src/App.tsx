import { useEffect, useState } from "react"
import { ChartBar, Clock, FolderSimple, SignOut } from "@phosphor-icons/react"

import { RecentActivity, ThisWeek, Tiles, TeamNow, Timesheet } from "@/components/dashboard"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { dayIndex, type Data } from "@/lib/dashboard"
import logo from "@/logo.png"

function range(week: string): string {
  const day = (offset: number, year: boolean) =>
    new Date(Date.parse(week) + offset * 86_400_000).toLocaleDateString("en-US", {
      timeZone: "UTC",
      weekday: "short",
      month: "short",
      day: "numeric",
      ...(year ? { year: "numeric" } : {}),
    })
  return `${day(0, false)} – ${day(6, true)}`
}

function Sidebar({ me }: { me: Data["me"] }) {
  const links = [
    { href: "/dashboard", label: "Dashboard", icon: ChartBar, here: true },
    { href: "/", label: "Time", icon: Clock, here: false },
    ...(me.role === "owner" ? [{ href: "/projects", label: "Projects", icon: FolderSimple, here: false }] : []),
  ]
  return (
    <aside className="flex flex-col gap-6 border-b bg-sidebar p-4 md:sticky md:top-0 md:h-svh md:w-60 md:shrink-0 md:overflow-y-auto md:border-r md:border-b-0">
      <div className="flex items-center gap-2.5 px-2">
        <img src={logo} alt="" className="size-8" />
        <span className="text-lg">
          hive<b>time</b>
        </span>
      </div>
      <p className="m-0 px-2 text-xs font-bold tracking-[0.06em] text-muted-foreground">{me.organization.toUpperCase()}</p>
      <nav aria-label="Pages" className="flex flex-col gap-1">
        {links.map((l) => (
          <a
            key={l.href}
            href={l.href}
            aria-current={l.here ? "page" : undefined}
            className={`flex items-center gap-2.5 rounded-md px-2 py-2 text-sm font-semibold ${
              l.here ? "bg-sidebar-accent text-primary" : "text-muted-foreground hover:bg-sidebar-accent hover:text-foreground"
            }`}
          >
            <l.icon aria-hidden size={18} weight={l.here ? "fill" : "regular"} />
            {l.label}
          </a>
        ))}
      </nav>
      <form method="post" action="/logout" className="mt-auto flex items-center justify-between gap-2 border-t px-2 pt-4">
        <span className="min-w-0 truncate text-[13px] text-muted-foreground" title={me.email}>
          {me.email}
        </span>
        <button
          type="submit"
          aria-label="Log out"
          title="Log out"
          className="grid size-8 shrink-0 place-items-center rounded-md text-muted-foreground hover:bg-sidebar-accent hover:text-foreground"
        >
          <SignOut aria-hidden size={18} />
        </button>
      </form>
    </aside>
  )
}

export function App() {
  const [data, setData] = useState<Data | null>(null)
  const [failed, setFailed] = useState(false)
  const [everyone, setEveryone] = useState(true)

  useEffect(() => {
    fetch("/dashboard/data")
      .then((res) => {
        // A lost session ends on the login page, which comes back as HTML.
        if (res.redirected || !res.headers.get("content-type")?.includes("json")) {
          window.location.href = "/login"
          return null
        }
        if (!res.ok) throw new Error(String(res.status))
        return res.json() as Promise<Data>
      })
      .then((body) => body && setData(body))
      .catch(() => setFailed(true))
  }, [])

  if (!data)
    return (
      <main className="grid min-h-svh place-items-center text-sm text-muted-foreground" aria-busy={!failed}>
        {failed ? "The Dashboard could not load. Reload the page to try again." : "Loading…"}
      </main>
    )

  const owner = data.me.role === "owner"
  const all = owner && everyone
  const pieces = all ? data.pieces : data.pieces.filter((p) => p.user_id === data.me.id)
  const rows = all ? data.timesheet : data.timesheet.filter((r) => r.user_id === data.me.id)
  const today = dayIndex(data.week, data.today)

  return (
    <div className="md:flex">
      <Sidebar me={data.me} />
      <main className="flex min-w-0 flex-1 flex-col gap-4 p-4 md:p-6">
        <header className="flex flex-wrap items-end justify-between gap-3">
          <div className="flex flex-col gap-1">
            <h1 className="m-0 text-2xl font-bold">Dashboard</h1>
            <span className="text-sm text-muted-foreground">{range(data.week)}</span>
          </div>
          {owner && (
            <Tabs value={everyone ? "all" : "me"} onValueChange={(v) => setEveryone(v === "all")}>
              <TabsList variant="line" aria-label="Whose time">
                <TabsTrigger value="me">ME</TabsTrigger>
                <TabsTrigger value="all">ALL</TabsTrigger>
              </TabsList>
            </Tabs>
          )}
        </header>
        <Tiles pieces={pieces} today={today} />
        <div className="grid gap-4 lg:grid-cols-2">
          <RecentActivity />
          <Timesheet rows={rows} everyone={all} />
        </div>
        <div className="flex flex-wrap items-start gap-4">
          <ThisWeek pieces={pieces} today={today} everyone={all} member={!owner} city={data.city} week={data.week} />
          {all && <TeamNow />}
        </div>
      </main>
    </div>
  )
}
