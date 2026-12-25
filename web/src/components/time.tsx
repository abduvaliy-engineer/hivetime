import { useEffect, useId, useRef, useState } from "react"
import { flushSync } from "react-dom"
import {
  CaretLeft,
  CaretRight,
  PencilSimple,
  Trash,
} from "@phosphor-icons/react"

import { Shell } from "@/components/shell"
import { Button } from "@/components/ui/button"
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card"
import { Input } from "@/components/ui/input"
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
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { hms, taskName, weekRange } from "@/lib/dashboard"
import { request } from "@/lib/projects"
import {
  clock,
  dayGroups,
  dayName,
  daysNote,
  editBody,
  reasonError,
  shiftWeek,
  toInput,
  weekParam,
  type Change,
  type DayGroup,
  type Draft,
  type EditBody,
  type Entry,
  type TimeData,
} from "@/lib/time"

type Actions = {
  editEntry: (entry: Entry, body: EditBody) => Promise<void>
  deleteEntry: (entry: Entry, reason: string) => Promise<void>
}

const EDGE_CELLS =
  "[&_td:first-child]:pl-4 [&_td:last-child]:pr-4 [&_th:first-child]:pl-4 [&_th:last-child]:pr-4"

const reasonOf = (e: unknown) => (e instanceof Error ? e.message : String(e))

function Field({
  label,
  error,
  className,
  ...props
}: { label: string; error?: string } & React.ComponentProps<typeof Input>) {
  const id = useId()
  return (
    <div className={`flex flex-col gap-1 ${className ?? ""}`}>
      <label htmlFor={id}>{label}</label>
      <Input
        id={id}
        aria-invalid={error !== undefined}
        aria-describedby={error ? `${id}-error` : undefined}
        autoComplete="off"
        {...props}
      />
      {error && (
        <p id={`${id}-error`} role="alert" className="m-0 text-destructive">
          {error}
        </p>
      )}
    </div>
  )
}

// Edits or deletes one entry in place of its row; both need a reason (Q24, Q28).
function EntryForm({
  entry,
  mode,
  city,
  editEntry,
  deleteEntry,
  onClose,
}: {
  entry: Entry
  mode: "edit" | "delete"
  city: string
  onClose: () => void
} & Actions) {
  const [draft, setDraft] = useState<Draft>({
    start: toInput(entry.start),
    stop: toInput(entry.stop),
    reason: "",
  })
  const [problem, setProblem] = useState<{
    field?: keyof Draft
    error: string
  } | null>(null)
  const [saving, setSaving] = useState(false)
  const form = useRef<HTMLFormElement>(null)
  const id = useId()
  const deleting = mode === "delete"

  const field = (name: keyof Draft) => ({
    name,
    value: draft[name],
    error: problem?.field === name ? problem.error : undefined,
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => {
      setDraft({ ...draft, [name]: e.target.value })
      setProblem(null)
    },
  })

  function refuse(name: keyof Draft, error: string) {
    setProblem({ field: name, error })
    form.current?.querySelector<HTMLInputElement>(`[name=${name}]`)?.focus()
  }

  async function save(event: React.FormEvent) {
    event.preventDefault()
    if (saving) return
    let action: () => Promise<void>
    if (deleting) {
      const error = reasonError(draft.reason)
      if (error) return refuse("reason", error)
      action = () => deleteEntry(entry, draft.reason.trim())
    } else {
      const edit = editBody(entry, draft)
      if ("error" in edit) return refuse(edit.field, edit.error)
      action = () => editEntry(entry, edit.body)
    }
    setSaving(true)
    setProblem(null)
    try {
      await action()
    } catch (e) {
      setProblem({ error: reasonOf(e) })
      setSaving(false)
    }
  }

  return (
    <form
      ref={form}
      onSubmit={save}
      onKeyDown={(e) => e.key === "Escape" && !saving && onClose()}
      aria-labelledby={`${id}-title`}
      noValidate
      className="flex flex-col gap-3 py-1"
    >
      <p id={`${id}-title`} className="m-0 font-medium wrap-anywhere">
        {deleting ? "Delete" : "Edit"} {taskName(entry.task)},{" "}
        {clock(entry.start)} to {clock(entry.stop)}
        <span className="text-muted-foreground"> · {entry.person}</span>
      </p>
      {deleting && (
        <p className="m-0 text-muted-foreground">
          Its {hms(entry.seconds)} stop counting. You cannot undo this on the
          web. The change history keeps the times and your reason.
        </p>
      )}
      <div className="flex flex-wrap items-start gap-3">
        {!deleting && (
          <>
            <Field
              label={`Start (${city})`}
              type="datetime-local"
              autoFocus
              {...field("start")}
            />
            <Field
              label={`Stop (${city})`}
              type="datetime-local"
              {...field("stop")}
            />
          </>
        )}
        <Field
          label="Reason"
          className="min-w-56 flex-1"
          placeholder={
            deleting ? "Tracked on the wrong task" : "Forgot to stop the timer"
          }
          autoFocus={deleting}
          {...field("reason")}
        />
      </div>
      {problem && !problem.field && (
        <p role="alert" className="m-0 text-destructive">
          {problem.error}
        </p>
      )}
      <div className="flex gap-2">
        <Button
          type="submit"
          variant={deleting ? "destructive" : "default"}
          disabled={saving}
        >
          {deleting ? "Delete entry" : "Save"}
        </Button>
        <Button
          type="button"
          variant="ghost"
          disabled={saving}
          onClick={onClose}
        >
          Cancel
        </Button>
      </div>
    </form>
  )
}

function EntryRow({
  entry,
  day,
  people,
  city,
  editEntry,
  deleteEntry,
}: { entry: Entry; day: string; people: boolean; city: string } & Actions) {
  const [mode, setMode] = useState<"edit" | "delete" | null>(null)
  const editButton = useRef<HTMLButtonElement>(null)
  const deleteButton = useRef<HTMLButtonElement>(null)
  const note = daysNote(entry)
  const name = `${taskName(entry.task)}, ${clock(entry.start)}`

  if (mode)
    return (
      <TableRow>
        <TableCell colSpan={people ? 7 : 6} className="whitespace-normal">
          <EntryForm
            entry={entry}
            mode={mode}
            city={city}
            // A saved entry can stay in this row, so the form closes itself.
            editEntry={async (entry, body) => {
              await editEntry(entry, body)
              setMode(null)
            }}
            deleteEntry={async (entry, reason) => {
              await deleteEntry(entry, reason)
              setMode(null)
            }}
            onClose={() => {
              const button = mode === "edit" ? editButton : deleteButton
              flushSync(() => setMode(null))
              button.current?.focus()
            }}
          />
        </TableCell>
      </TableRow>
    )

  return (
    <TableRow>
      <TableCell className="w-full min-w-40 wrap-anywhere whitespace-normal">
        {taskName(entry.task)}
        <span className="block text-muted-foreground">{entry.project}</span>
        {note && <span className="block text-muted-foreground">{note}</span>}
      </TableCell>
      {people && (
        <TableCell className="max-w-48 truncate" title={entry.person}>
          {entry.person}
        </TableCell>
      )}
      <TableCell className="font-mono">{clock(entry.start, day)}</TableCell>
      <TableCell className="font-mono">{clock(entry.stop, day)}</TableCell>
      <TableCell className="text-right font-mono">
        {hms(entry.seconds)}
      </TableCell>
      <TableCell className="text-right font-mono">
        {entry.activity === null ? "–" : `${entry.activity}%`}
      </TableCell>
      <TableCell className="text-right">
        <span className="inline-flex gap-1">
          <Button
            ref={editButton}
            variant="ghost"
            size="icon"
            aria-label={`Edit ${name}`}
            title="Edit"
            onClick={() => setMode("edit")}
          >
            <PencilSimple />
          </Button>
          <Button
            ref={deleteButton}
            variant="ghost"
            size="icon"
            aria-label={`Delete ${name}`}
            title="Delete"
            onClick={() => setMode("delete")}
          >
            <Trash />
          </Button>
        </span>
      </TableCell>
    </TableRow>
  )
}

function DayCard({
  group,
  people,
  city,
  ...actions
}: { group: DayGroup; people: boolean; city: string } & Actions) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>
          <h2 className="m-0">{dayName(group.date)}</h2>
        </CardTitle>
        <CardAction className="font-mono">
          <span className="sr-only">Tracked on this day: </span>
          {hms(group.seconds)}
        </CardAction>
      </CardHeader>
      <CardContent className="px-0">
        {group.entries.length === 0 ? (
          <p className="m-0 px-4 py-2 text-xs text-muted-foreground">
            Continues from an entry of an earlier day.
          </p>
        ) : (
          <Table className={EDGE_CELLS}>
            <TableHeader>
              <TableRow>
                <TableHead>Task</TableHead>
                {people && <TableHead>Person</TableHead>}
                <TableHead>Start</TableHead>
                <TableHead>Stop</TableHead>
                <TableHead className="text-right">Duration</TableHead>
                <TableHead className="text-right">Activity</TableHead>
                <TableHead>
                  <span className="sr-only">Actions</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {group.entries.map((entry) => (
                <EntryRow
                  key={entry.id}
                  entry={entry}
                  day={group.date}
                  people={people}
                  city={city}
                  {...actions}
                />
              ))}
            </TableBody>
          </Table>
        )}
      </CardContent>
    </Card>
  )
}

function span(start: string, stop: string): string {
  return `${clock(start)} to ${clock(stop, start.slice(0, 10))}`
}

function Changes({ changes, people }: { changes: Change[]; people: boolean }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>
          <h2 className="m-0">Changes</h2>
        </CardTitle>
        <CardDescription>
          Edits and deletes of this week&apos;s time, newest first
        </CardDescription>
      </CardHeader>
      <CardContent className="px-0">
        {changes.length === 0 ? (
          <p className="m-0 px-4 py-2 text-xs text-muted-foreground">
            No changes to this week&apos;s time.
          </p>
        ) : (
          <Table className={EDGE_CELLS}>
            <TableHeader>
              <TableRow>
                <TableHead>Changed</TableHead>
                <TableHead>Task</TableHead>
                <TableHead>Before</TableHead>
                <TableHead>After</TableHead>
                <TableHead>Reason</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {changes.map((change) => (
                <TableRow key={change.id}>
                  <TableCell>
                    <span className="font-mono">
                      {clock(change.changed_at)}
                    </span>
                    <span className="block text-muted-foreground">
                      by {change.changed_by}
                    </span>
                  </TableCell>
                  <TableCell className="min-w-32 wrap-anywhere whitespace-normal">
                    {taskName(change.task)}
                    <span className="block text-muted-foreground">
                      {people
                        ? `${change.project} · ${change.person}`
                        : change.project}
                    </span>
                  </TableCell>
                  <TableCell className="font-mono">
                    {span(change.old_start, change.old_stop)}
                  </TableCell>
                  <TableCell className="font-mono">
                    {change.new_start && change.new_stop
                      ? span(change.new_start, change.new_stop)
                      : "Deleted"}
                  </TableCell>
                  <TableCell className="min-w-40 wrap-anywhere whitespace-normal">
                    {change.reason}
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

const load = (week: string | null) =>
  request<TimeData>("GET", week ? `time?week=${week}` : "time")

const EVERYONE = "everyone"

export function TimePage() {
  const [data, setData] = useState<TimeData | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [person, setPerson] = useState(EVERYONE)
  const [status, setStatus] = useState("")
  const title = useRef<HTMLHeadingElement>(null)
  // Counts the loads, so a slow answer never replaces the week asked for after it.
  const latest = useRef(0)

  useEffect(() => {
    load(weekParam(window.location.search))
      .then(setData)
      .catch(() =>
        setError("The Time page could not load. Reload the page to try again.")
      )
  }, [])

  if (!data)
    return (
      <main
        className="grid min-h-svh place-items-center text-xs text-muted-foreground"
        aria-busy={!error}
      >
        {error ?? "Loading…"}
      </main>
    )

  // Null when a newer load took over.
  async function show(week: string | null): Promise<TimeData | null> {
    const turn = ++latest.current
    const fresh = await load(week)
    if (turn !== latest.current) return null
    setData(fresh)
    setError(null)
    return fresh
  }

  async function open(week: string | null) {
    setStatus("")
    try {
      const fresh = await show(week)
      // In the address, so a reload stays on the week.
      if (fresh) window.history.replaceState(null, "", `?week=${fresh.week}`)
    } catch {
      setError("This week could not load. Try again.")
    }
  }

  // The write is saved by now, so a failed reload must not read as a failed save.
  async function saved(done: (fresh: TimeData | null) => string) {
    try {
      setStatus(done(await show(data!.week)))
    } catch {
      setStatus(done(null))
      setError("Saved, but the week could not load again. Reload the page.")
    }
    // The row may be gone or on another day, so keyboard focus goes to the page title.
    title.current?.focus()
  }

  const actions: Actions = {
    editEntry: async (entry, body) => {
      await request("PATCH", `time/${entry.id}`, body)
      await saved((fresh) =>
        fresh && !fresh.entries.some((e) => e.id === entry.id)
          ? `${taskName(entry.task)} saved. It is now in another week.`
          : `${taskName(entry.task)} saved.`
      )
    },
    deleteEntry: async (entry, reason) => {
      await request("DELETE", `time/${entry.id}`, { reason })
      await saved(() => `${taskName(entry.task)} deleted.`)
    },
  }

  const owner = data.me.role === "owner"
  const mine = <T extends { user_id: number }>(rows: T[]) =>
    person === EVERYONE
      ? rows
      : rows.filter((r) => String(r.user_id) === person)
  const groups = dayGroups(mine(data.entries))
  const people = owner && person === EVERYONE
  const choices = [
    { value: EVERYONE, label: "Everyone" },
    ...data.people.map((p) => ({ value: String(p.id), label: p.name })),
  ]

  return (
    <Shell me={data.me} page="Time">
      <header className="flex flex-col gap-1">
        <h1
          ref={title}
          tabIndex={-1}
          className="m-0 text-2xl font-semibold outline-none"
        >
          Time
        </h1>
        <p className="m-0 text-sm text-muted-foreground">
          {weekRange(data.week)} · times on {data.city}&apos;s clock
        </p>
        <p role="status" className="m-0 min-h-4 text-xs text-primary">
          {status}
        </p>
      </header>
      <div className="flex flex-wrap items-center gap-2">
        <Button
          variant="outline"
          size="icon"
          aria-label="Previous week"
          title="Previous week"
          onClick={() => open(shiftWeek(data.week, -1))}
        >
          <CaretLeft />
        </Button>
        <Button variant="outline" onClick={() => open(null)}>
          This week
        </Button>
        <Button
          variant="outline"
          size="icon"
          aria-label="Next week"
          title="Next week"
          onClick={() => open(shiftWeek(data.week, 1))}
        >
          <CaretRight />
        </Button>
        {owner && (
          <Select
            items={choices}
            value={person}
            onValueChange={(v) => v && setPerson(v)}
          >
            <SelectTrigger aria-label="Person" className="max-w-64 min-w-40">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {choices.map((c) => (
                <SelectItem key={c.value} value={c.value}>
                  {c.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
        <span className="ml-auto text-sm">
          Tracked{" "}
          <span className="font-mono">
            {hms(groups.reduce((sum, g) => sum + g.seconds, 0))}
          </span>
        </span>
      </div>
      {error && (
        <p role="alert" className="m-0 text-xs text-destructive">
          {error}
        </p>
      )}
      {groups.length > 0 ? (
        groups.map((group) => (
          <DayCard
            // The week in the key closes a form left open on another week.
            key={`${data.week} ${group.date}`}
            group={group}
            people={people}
            city={data.city}
            {...actions}
          />
        ))
      ) : (
        <Card>
          <CardContent>
            <p className="m-0 py-6 text-center text-xs text-muted-foreground">
              No time tracked this week. People track with the hivetime desktop
              app.
            </p>
          </CardContent>
        </Card>
      )}
      <Changes changes={mine(data.changes)} people={people} />
    </Shell>
  )
}
