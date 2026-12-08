import { useEffect, useState } from "react"
import { ChartBar, SignOut } from "@phosphor-icons/react"

import {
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
  SidebarGroupLabel,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  SidebarTrigger,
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
  return (
    <Sidebar collapsible="icon">
      <SidebarHeader>
        {/* Collapsed to icons the toggle stays here, so the sidebar can always be opened again. */}
        <div className="flex items-center gap-2.5 px-2 py-1.5 group-data-[collapsible=icon]:px-0">
          <img
            src={logo}
            alt=""
            className="size-7 group-data-[collapsible=icon]:hidden"
          />
          <span className="text-base group-data-[collapsible=icon]:hidden">
            hive<b className="text-primary">time</b>
          </span>
          <SidebarTrigger className="ml-auto group-data-[collapsible=icon]:ml-0" />
        </div>
      </SidebarHeader>
      <SidebarContent>
        <SidebarGroup>
          <SidebarGroupLabel>{me.organization}</SidebarGroupLabel>
          {/* Time, Projects and Members join here as each page ships (Q150). */}
          <nav aria-label="Pages">
            <SidebarMenu>
              <SidebarMenuItem>
                <SidebarMenuButton
                  isActive
                  tooltip="Dashboard"
                  render={<a href="/dashboard" aria-current="page" />}
                >
                  <ChartBar weight="fill" />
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
          <header className="sticky top-0 z-10 flex h-12 shrink-0 items-center gap-2 border-b bg-background px-4">
            {/* On phones the sidebar is a drawer, so its toggle lives in this bar. */}
            <SidebarTrigger className="-ml-1 md:hidden" />
            <Separator
              orientation="vertical"
              className="mr-1 md:hidden data-vertical:h-4"
            />
            <h1 className="m-0 text-sm font-medium">Dashboard</h1>
            <span className="text-xs text-muted-foreground">
              {range(data.week)}
            </span>
            {owner && (
              <Tabs
                className="ml-auto"
                value={everyone ? "all" : "me"}
                onValueChange={(v) => setEveryone(v === "all")}
              >
                <TabsList aria-label="Whose time">
                  <TabsTrigger value="me">Me</TabsTrigger>
                  <TabsTrigger value="all">All</TabsTrigger>
                </TabsList>
              </Tabs>
            )}
          </header>
          <div className="flex min-w-0 flex-1 flex-col gap-4 p-4 md:p-6">
            <Tiles pieces={pieces} today={today} />
            <div className="grid gap-4 lg:grid-cols-2">
              <RecentActivity />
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
              {all && <TeamNow />}
            </div>
          </div>
        </SidebarInset>
      </SidebarProvider>
    </TooltipProvider>
  )
}
