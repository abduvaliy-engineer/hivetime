# Handoff: web Dashboard page

For the builder agent. Read `AGENTS.md`, `docs/DECISIONS.md` (Q35, Q48, Q49b to Q54, Q88 to Q140), `docs/DESIGN.md` and `GLOSSARY.md` first, and load the `apple-design` skill.

## Design
Clickable demo: https://claude.ai/artifact/KdrjEZB6qR1BBBGbirDZ1S
- One board: the sidebar, the header (Q114) and the Recent activity + Timesheet row. The screenshot frames are empty because no screenshots exist yet; their % badges are real.
- The board shows a read-only snapshot of real HumbleBee data from Dec 8. Build from the API, never from these numbers.
- Colors and fonts are the `docs/DESIGN.md` tokens; Manrope for text, IBM Plex Mono for every number. Contrast checked: muted `#a1a1a1` on card `#171717` is about 7:1, honey `#ffb902` on `#111111` about 11:1.

## Stack (Q49b)
React + Vite + shadcn/ui + Recharts in `web/`, built to static files that FastAPI serves (one service, one image). Start `web/` from the shadcn preset `b6XtzPPlzN` (Q136): open https://ui.shadcn.com/create?preset=b6XtzPPlzN, press Get Code, pick Vite, run the command it gives. That brings Mira style, Base UI, Phosphor icons, default radius and Inverted / Solid menus. Then set its CSS variables to the `docs/DESIGN.md` tokens (background `#111111`, card `#171717`, primary `#ffb902`, chart `#ffb902` / `#cd8900`, borders `#ffffff21`) and swap its fonts for Manrope (text) and IBM Plex Mono (numbers), bundled, no CDN. Login uses the httpOnly cookie the API accepts (Q53). The Jinja2 pages stay until each React page replaces them (Q54). This is the first web page, so its PR also sets up `web/` and the app shell (sidebar, top bar).

## What the page shows
Layout follows solidtime's Dashboard (layout only: solidtime is AGPL, so rebuild it in our own code with our tokens, copy no code or CSS; Q48).

Sidebar (Q104): the logo `desktop/assets/logo-256.png` (honeycomb cell with a clock, Q35) at 30 px with the wordmark "hive" + bold honey "time", as in the old `base.html`; the organization name under it; Dashboard, Time; a small "Manage" heading over Projects, Members; the person's initial, name and a Settings icon button at the bottom. No timer, no search. Below 768 px the sidebar stacks above the content.

Header (Q114 to Q117, from Hubstaff's Dashboard):
- "Dashboard" (24 px, 800), and under it the Monday week in muted 14 px: "Mon, Dec 7 – Sun, Dec 13, 2026".
- ME / ALL tabs for an Owner or Project manager, ALL selected by default; a Member gets no tabs. Use shadcn `Tabs` (Base UI gives `role="tab"`, `aria-selected` and arrow keys). Selected tab: `#f1f1f1` text with a 2 px honey underline; the other muted. ME passes `member_id=<own id>` to every totals call on the page; ALL passes none.
- Three tiles in a row (wrap under 900 px): WEEKLY ACTIVITY (hours-weighted %), WORKED THIS WEEK (`h:mm:ss`), PROJECTS WORKED (distinct projects with time this week). Label 12 px bold muted caps, value 28 px IBM Plex Mono.
- Under each value, the change from last week: honey "▲ 6%" when up, muted "▼ 6:23:22" when down, muted "– no time last week" when last week is empty. Arrows never carry the meaning alone: the sign is in the words for screen readers (for example `aria-label="Up 6% from last week"`).
- On the right of each tile, a 104 x 40 honey line of the week's days up to today (no points for future days, a dot on today; a day with no activity measured has no point on the activity line). The svg has an `aria-label` listing each day's value.
- Data: two calls, totals `from&to&group=day&sub_group=project` for this week and for last week. Days give hours and activity; the project sub-rows give projects per day and, as a set, projects this week.
- No "Manage widgets" and no ⋮ menus (Q117).

Card titles sit inside each card in 12 px bold muted caps, like the header tiles (Q122).

Row of two cards under the header (Q119 to Q121, from Hubstaff), each with a link at the bottom. No Changes card (Q112), no Last 7 days card (Q113), no Recently tracked (the Timesheet replaces it, Q121). Team now (Q95, backend PR 6) sits beside This week (Q126) and shows on ALL only (Q127): title TEAM NOW with "3 of 12 tracking" at the right; per person a honey dot, name · city, task · project, "since 23:08", elapsed.

| Part | Content | Data |
|---|---|---|
| RECENT ACTIVITY (Q119) | 3 x 2 grid of the latest 6 screenshots in scope, newest first, one per 10-minute block. Each tile is only the screenshot (16:10, rounded 6 px) with the block's activity % as a honey badge in its top-right corner ("–" when not measured). A tile is a link that opens the full screenshot; its `aria-label` says time, person, task and % ("Screenshot 23:10 to 23:20, reverse engineering, activity 70%"). On hover and keyboard focus (Q125) the tile dims (`#111111` at 70%) and shows a "View screen" pill centered and the screenshot's date and time at the bottom ("Tue, Dec 8, 2026 23:10", on the tracker's clock); the % badge stays on top; the fade is 150 ms and off under reduced motion. "View activity ›" opens the Time page for today. | backend "Screenshots" (phase 4); until it ships the card shows its empty line |
| TIMESHEET (Q120) | Today's entries in scope, the latest 5, oldest first. Columns Project (a muted circle with the project's initial, the project name, the task under it, cut at 160 px), Date ("Tue, Dec 8", no year), Start time, Stop time, Duration (`h:mm:ss`); under ALL with more than one person, a Person column. A running entry shows "Running" in honey and counts to now. No amount. "View daily timesheet ›" opens the Time page for today. | entries list `from=<today>&to=<today>` (PR 3), running entries (PR 6), each entry's `timezone` for its clock (PR 3b) |

Task names written as a Markdown link show only the link text, cut with "…" and the full name on hover (Q123). Activity badges are honey only (Q124).

This week (Q108 to Q110, Q126 to Q132): a card titled THIS WEEK, with Team now beside it on the right (ALL only; it wraps under below 900 px). Top to bottom:
- Hour honeycomb (Q129, Q130): 7 rows labeled only Mon to Sun (no dates; today's label in honey) of 24 pointy-top hexagons that share the card's width (aspect 24:28, 3 px gap, odd rows shifted half a cell and nested a quarter cell up, like a honeycomb; it fits the card with no scrolling at desktop widths), hours 00, 04, 08, 12, 16, 20 labeled above, the day's total (`h:mm`) at the end of each row. Each hour is on the tracker's own clock (Q102), so a Seoul 09:00 lands in column 09. Shade = minutes tracked in the hour: none `#ffffff14`, 1 to 15 `#ffb90240`, 16 to 30 `#ffb90280`, 31 to 45 `#ffb902bf`, 46 to 60 `#ffb902`; future days `#ffffff08`. On ALL a cell counts people tracking in that hour instead (same five steps, scaled to the most in any hour). Legend "Less ⬢⬢⬢⬢⬢ More" under it. Draw it as SVG or CSS `clip-path`, not Recharts.
- Hover a cell for "Tue 17:00 to 18:00 · 23 min · BR-300: ..." (on ALL: "3 people"). Cells are not focusable; each row is one link to the Time page for that day, with `aria-label` "Tue Dec 8: 1:35 tracked, 17:00 to 19:00, 22:00 to 24:00" (Q132). Below 600 px of card width the grid scrolls sideways. Any sideways scroll on the page (honeycomb, Timesheet, Group by table) uses a thin dark scrollbar (thumb `#ffffff2e`, no track), never the bright default (Q135).
- No streak, no consistency (Q131). Data: totals `group=day&sub_group=hour` (backend PR 4 gets `hour`, split on each entry's own clock).
- Under the honeycomb, a divider row: "Group by [People] and [Projects]" (two selects; choices People, Projects, Tasks; the second never repeats the first). Owner and Project manager start on People, Member on Projects and has no People choice. Table columns Name, Duration, Activity; a first-level row is a button with `aria-expanded` that opens its second-level rows; the first row starts open. Last row: Total (summed Duration, hours-weighted average Activity).
- No tiles here: the header tiles replace Tracked, Activity and People tracked (Q118).
- No billable time, amount or cost, no donut (Q109).
- Data: totals `group=<first>&sub_group=<second>` for the table, `group=day` for the chart.

Empty (Q99): each card and the chart show one line, for example "No time tracked yet. People track with the hivetime desktop app."

Scope by role (Q92): Owner = organization; Project manager = own time plus the projects they manage; Member = own time only.

Timezones (Q101, Q102): no switch and no timezone picker. Every time shows on the clock of the person who tracked it, with their city next to the name ("Minjun · Seoul", 09:00 to 18:00), and days split at their own midnight. (Hubstaff's picker defaults to the viewer's zone, which turned a Seoul 08:00 start into 04:00 for a viewer in Tashkent; that is the confusion this avoids.)

## Accessibility (built into the demo, keep it)
- Real `<a>` and `<button>` elements; the account button has an `aria-label`.
- The week chart has an `aria-label` listing every day's hours; Recharts gets the same. Group-by selects have `<label>`s.
- Visible focus ring: 2 px `#ffb902`, offset 2 px.
- Body text 14 px, labels 13 px, nothing under 11 px.

## Tests to write first
- Timesheet: a running entry shows "Running"; a task stored as `[BR-300: X](https://...)` shows "BR-300: X"; Recent activity shows at most 6 tiles, newest first.
- Owner sees Team now and starts grouped by People; Member sees no Team now, no People choice, and starts on Projects; a Project manager sees only their projects' people.
- Group by Projects and Tasks: opening a project row shows its tasks; the Total row equals the Worked this week tile.
- Header: an Owner sees ME / ALL with ALL selected, and ME shows only their own hours; a Member sees no tabs. A week up on last week shows ▲ in honey, a week down shows ▼, and an empty last week shows "– no time last week".
- Minjun's entry tracked in `Asia/Seoul` shows 09:00 to 18:00 with "Seoul" in a browser set to Tashkent.
- A new organization with no entries shows the empty line in every card.

## Release and order (Q137 to Q140)
- This page is release 1 of the web app, a 0.x minor (Q138). Time, Projects and Members follow as their own releases, each designed first.
- Login stays the Jinja2 `/login` page for now (Q139); after login it sends the person to the React Dashboard.
- Build backend PR 4 first (`member_id`, `hour`, `sub_group` on totals), then this page (Q140). Until PR 6 lands, the Timesheet shows no running entry and Team now shows its empty line; until screenshots land, Recent activity shows its empty line.

## Built (PR #21, merged into `dev` and deployed 2026-12-09)
- Backend: `GET /dashboard/data` (Q147) in `server/app/services/dashboard.py`, tested in `server/tests/test_web_dashboard.py`. Entries are still read on Tashkent's clock until PR 3b adds their timezone.
- Web: `web/src/App.tsx` (sidebar, header, ME / ALL), `web/src/components/dashboard.tsx` (cards), `web/src/lib/dashboard.ts` (sums, honeycomb, Group by), tests in `web/src/lib/dashboard.test.ts`.
- Docker: `server/Dockerfile` builds `web/` (Q149); run `docker compose up --build` in `server/`.
- Recent activity (Q164): the latest 6 screenshots from `/dashboard/data`, images from `/dashboard/screenshots/{id}/image`; view only.
- Old pages: the Jinja2 Hours, Projects and Screenshots pages are gone (Q150, Q165); `/` redirects to `/dashboard`, and This week rows and the Timesheet no longer link to a Time page.
- Not yet: Running in the Timesheet and Team now (PR 6), deleting a screenshot from the web, Project manager role, the person's own timezone (PR 3b). Each card shows its empty line until then.

## Open
- The demo hides Members in the sidebar for anyone but the Owner. Confirm when the Members page is grilled.
