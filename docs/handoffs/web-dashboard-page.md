# Handoff: web Dashboard page

For the builder agent. Read `AGENTS.md`, `docs/DECISIONS.md` (Q35, Q48, Q49b to Q54, Q88 to Q110), `docs/DESIGN.md` and `GLOSSARY.md` first, and load the `apple-design` skill.

## Design
Clickable demo: https://claude.ai/artifact/KdrjEZB6qR1BBBGbirDZ1S
- Tweaks › View as switches Owner, Project manager (Dilnoza on Website) and Member (Aziz).
- Its people and hours are demo data. Build from the API, never from these numbers.
- Colors and fonts are the `docs/DESIGN.md` tokens; Manrope for text, IBM Plex Mono for every number. Contrast checked: muted `#a1a1a1` on card `#171717` is about 7:1, honey `#ffb902` on `#111111` about 11:1.

## Stack (Q49b)
React + Vite + shadcn/ui + Recharts in `web/`, built to static files that FastAPI serves (one service, one image). Login uses the httpOnly cookie the API accepts (Q53). The Jinja2 pages stay until each React page replaces them (Q54). This is the first web page, so its PR also sets up `web/` and the app shell (sidebar, top bar).

## What the page shows
Layout follows solidtime's Dashboard (layout only: solidtime is AGPL, so rebuild it in our own code with our tokens, copy no code or CSS; Q48).

Sidebar (Q104): the logo `desktop/assets/logo-256.png` (honeycomb cell with a clock, Q35) at 30 px with the wordmark "hive" + bold honey "time", as in the old `base.html`; the organization name under it; Dashboard, Time; a small "Manage" heading over Projects, Members; the person's initial, name and a Settings icon button at the bottom. No timer, no search. Below 768 px the sidebar stacks above the content.

Section titles sit above each card with a 16 px stroke icon (Q105).

Row of cards, in this order (Q107); a Member has no Team now, so three:

| Part | Content | Data |
|---|---|---|
| Recently tracked (Q97) | 5 latest tasks in scope: task, project under it, this week's hours; click opens Time filtered to the task | entries list, last 7 days, `limit=50`: first 5 distinct tasks; hours from totals `group=task` (Q111) |
| Last 7 days (Q106) | rows Today, Yesterday, 2 days ago to 6 days ago; each a thin honey bar (width = share of the busiest day), hours, activity % | totals `group=day`, 7 days |
| Team now (Q95) | "3 of 12 tracking" next to the title; running entries of people seen in the last 5 min: name, city, task, "since 15:46", elapsed; refetch every 30 s | backend PR 6 |
| Changes (Q98) | last 5 changes in scope: who, city, date; Edited/Deleted with times before and after; reason in quotes; "See all" next to the title | `/api/time-entries/changes`, `limit=5` |

This week (Q108 to Q110), a two-column block:
- Left: a bar chart of hours Mon to Sun (honey bars, today's in `#cd8900`, empty days a thin `#ffffff21` line, hours above each bar); a bar opens the Time page for that day. Recharts.
- Under it: "Group by [People] and [Projects]" (two selects; choices People, Projects, Tasks; the second never repeats the first). Owner and Project manager start on People, Member on Projects and has no People choice. Table columns Name, Duration, Activity; a first-level row is a button with `aria-expanded` that opens its second-level rows; the first row starts open. Last row: Total (summed Duration, hours-weighted average Activity).
- Right: tiles Tracked, Activity, People tracked ("4 of 12"); a Member gets only Tracked and Activity.
- No billable time, amount or cost, no donut (Q109).
- Data: totals `group=<first>&sub_group=<second>` for the table, `group=day` for the chart and tiles.

Empty (Q99): each card and the chart show one line, for example "No time tracked yet. People track with the hivetime desktop app."

Scope by role (Q92): Owner = organization; Project manager = own time plus the projects they manage; Member = own time only.

Timezones (Q101, Q102): no switch and no timezone picker. Every time shows on the clock of the person who tracked it, with their city next to the name ("Minjun · Seoul", 09:00 to 18:00), and days split at their own midnight. (Hubstaff's picker defaults to the viewer's zone, which turned a Seoul 08:00 start into 04:00 for a viewer in Tashkent; that is the confusion this avoids.)

## Accessibility (built into the demo, keep it)
- Real `<a>` and `<button>` elements; the account button has an `aria-label`.
- The week chart has an `aria-label` listing every day's hours; Recharts gets the same. Group-by selects have `<label>`s.
- Visible focus ring: 2 px `#ffb902`, offset 2 px.
- Body text 14 px, labels 13 px, nothing under 11 px.

## Tests to write first
- Owner sees Team now and starts grouped by People; Member sees no Team now, no People choice, and starts on Projects; a Project manager sees only their projects' people.
- Group by Projects and Tasks: opening a project row shows its tasks; the Total row equals the Tracked tile.
- Minjun's entry tracked in `Asia/Seoul` shows 09:00 to 18:00 with "Seoul" in a browser set to Tashkent.
- A new organization with no entries shows the empty line in every card.

## Open (settle with Abduvaliy before building)
- The demo hides Members in the sidebar for anyone but the Owner. Confirm when the Members page is grilled.
- The login page is not designed yet.
- Waits for backend PRs 3, 4 (with `sub_group`) and 6.
