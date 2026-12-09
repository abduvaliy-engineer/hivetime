import { useEffect, useState } from "react"
import { SidebarIcon, SignOut, SquaresFour } from "@phosphor-icons/react"

import {
  MyTasks,
  RecentActivity,
  ThisWeek,
  Tiles,
  TeamNow,
  Timesheet,
} from "@/components/dashboard"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  SidebarTrigger,
  useSidebar,
} from "@/components/ui/sidebar"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { TooltipProvider } from "@/components/ui/tooltip"
import { dayIndex, type Data } from "@/lib/dashboard"
import logo from "@/logo.png"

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

function AppSidebar({ me }: { me: Data["me"] }) {
  const { state, isMobile, toggleSidebar } = useSidebar()
  return (
    <Sidebar collapsible="icon">
      <SidebarHeader>
        {state === "collapsed" && !isMobile ? (
          // Collapsed, the logo is the way back: it turns into the toggle on hover or focus (Q152).
          <button
            type="button"
            onClick={toggleSidebar}
            aria-label="Open sidebar"
            title="Open sidebar"
            className="group/logo grid size-8 place-items-center rounded-md hover:bg-sidebar-accent focus-visible:bg-sidebar-accent"
          >
            <img
              src={logo}
              alt=""
              className="size-7 group-hover/logo:hidden group-focus-visible/logo:hidden"
            />
            <SidebarIcon className="hidden size-4 group-hover/logo:block group-focus-visible/logo:block" />
          </button>
        ) : (
          <div className="flex items-center gap-2.5 px-2 py-1.5">
            <img src={logo} alt="" className="size-8" />
            <span className="flex min-w-0 flex-col leading-tight">
              <span className="text-base">
                hive<b className="text-primary">time</b>
              </span>
              <span className="truncate text-xs text-muted-foreground">
                {me.organization}
              </span>
            </span>
            <SidebarTrigger className="ml-auto" />
          </div>
        )}
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup>
          {/* Time, Projects and Members join here as each page ships (Q150). */}
          <nav aria-label="Pages">
            <SidebarMenu>
              <SidebarMenuItem>
                <SidebarMenuButton
                  isActive
                  tooltip="Dashboard"
                  render={<a href="/dashboard" aria-current="page" />}
                >
                  <SquaresFour className="text-primary" />
                  <span>Dashboard</span>
                </SidebarMenuButton>
              </SidebarMenuItem>
            </SidebarMenu>
          </nav>
        </SidebarGroup>
      </SidebarContent>
      <SidebarFooter>
        <form
          method="post"
          action="/logout"
          className="flex items-center justify-between gap-2 px-2 group-data-[collapsible=icon]:px-0"
        >
          <span
            className="min-w-0 truncate text-xs text-muted-foreground group-data-[collapsible=icon]:hidden"
            title={me.email}
          >
            {me.email}
          </span>
          <Button
            type="submit"
            variant="ghost"
            size="icon"
            aria-label="Log out"
            title="Log out"
          >
            <SignOut />
          </Button>
        </form>
      </SidebarFooter>
    </Sidebar>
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
        if (
          res.redirected ||
          !res.headers.get("content-type")?.includes("json")
        ) {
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
    <TooltipProvider>
      <SidebarProvider>
        <AppSidebar me={data.me} />
        <SidebarInset>
          {/* On phones the sidebar is a drawer, so its toggle gets a slim bar of its own (Q157). */}
          <div className="sticky top-0 z-10 flex h-12 items-center gap-2 border-b bg-background px-4 md:hidden">
            <SidebarTrigger className="-ml-1" />
            <Separator orientation="vertical" className="data-vertical:h-4" />
            <span className="text-sm">
              hive<b className="text-primary">time</b>
            </span>
          </div>
          <div className="flex min-w-0 flex-1 flex-col gap-4 p-4 md:p-6">
            <header className="flex flex-col gap-1">
              <h1 className="m-0 text-2xl font-semibold">Dashboard</h1>
              <p className="m-0 text-sm text-muted-foreground">
                {range(data.week)}
              </p>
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
          </div>
        </SidebarInset>
      </SidebarProvider>
    </TooltipProvider>
  )
}
