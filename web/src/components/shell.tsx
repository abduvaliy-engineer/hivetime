import { useEffect } from "react"
import {
  Folders,
  SidebarIcon,
  SignOut,
  SquaresFour,
  UsersThree,
} from "@phosphor-icons/react"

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
import { TooltipProvider } from "@/components/ui/tooltip"
import type { Data } from "@/lib/dashboard"
import { pagesFor, type Page } from "@/lib/pages"
import logo from "@/logo.png"

type Me = Data["me"]

const ICONS = {
  Dashboard: SquaresFour,
  Projects: Folders,
  Members: UsersThree,
} satisfies Record<Page, unknown>

function AppSidebar({ me, page }: { me: Me; page: Page }) {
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
          {/* Time joins here when its page ships (Q160). */}
          <nav aria-label="Pages">
            <SidebarMenu>
              {pagesFor(me.role).map(({ name, href }) => {
                const Icon = ICONS[name]
                return (
                  <SidebarMenuItem key={name}>
                    <SidebarMenuButton
                      isActive={name === page}
                      tooltip={name}
                      render={
                        <a
                          href={href}
                          aria-current={name === page ? "page" : undefined}
                        />
                      }
                    >
                      <Icon className={name === page ? "text-primary" : ""} />
                      <span>{name}</span>
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                )
              })}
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

// The frame every page shares: sidebar, phone bar and content column.
export function Shell({
  me,
  page,
  children,
}: {
  me: Me
  page: Page
  children: React.ReactNode
}) {
  useEffect(() => {
    document.title = `${page} · hivetime`
  }, [page])

  return (
    <TooltipProvider>
      <SidebarProvider>
        <AppSidebar me={me} page={page} />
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
            {children}
          </div>
        </SidebarInset>
      </SidebarProvider>
    </TooltipProvider>
  )
}
