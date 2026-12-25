import { useEffect, useId, useRef, useState } from "react"
import { flushSync } from "react-dom"
import {
  Archive,
  ArrowCounterClockwise,
  CaretDown,
  CaretRight,
  Check,
  PencilSimple,
  Plus,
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
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { taskName } from "@/lib/dashboard"
import {
  nameError,
  request,
  split,
  withProject,
  withTask,
  type Project,
  type ProjectsData,
  type Task,
} from "@/lib/projects"

type Changes = { name?: string; archived?: boolean }

type Actions = {
  addTask: (project: Project, name: string) => Promise<void>
  editProject: (project: Project, changes: Changes) => Promise<void>
  editTask: (task: Task, changes: Changes) => Promise<void>
}

const reason = (e: unknown) => (e instanceof Error ? e.message : String(e))
const count = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`

// One name field for new and renamed projects and tasks; it stays open with a message when saving fails.
function NameForm({
  label,
  submit,
  initial = "",
  onSave,
  onCancel,
}: {
  label: string
  submit: string
  initial?: string
  onSave: (name: string) => Promise<void>
  onCancel?: () => void
}) {
  const [name, setName] = useState(initial)
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  const errorId = useId()

  async function save(event: React.FormEvent) {
    event.preventDefault()
    if (saving) return
    const problem = nameError(name)
    setError(problem)
    input.current?.focus()
    if (problem) return
    if (onCancel && name.trim() === initial) return onCancel()
    setSaving(true)
    try {
      await onSave(name.trim())
      setName("")
    } catch (e) {
      setError(reason(e))
    } finally {
      setSaving(false)
    }
  }

  return (
    <form
      onSubmit={save}
      onKeyDown={(e) => e.key === "Escape" && onCancel?.()}
      className="flex min-w-0 flex-1 flex-col gap-1"
      noValidate
    >
      <div className="flex gap-2">
        <Input
          ref={input}
          // Only a rename form can be cancelled, and it opens where its button was.
          autoFocus={onCancel !== undefined}
          value={name}
          onChange={(e) => {
            setName(e.target.value)
            setError(null)
          }}
          aria-label={label}
          placeholder={label}
          aria-invalid={error !== null}
          aria-describedby={error ? errorId : undefined}
          autoComplete="off"
        />
        <Button
          type="submit"
          variant={onCancel ? "default" : "outline"}
          disabled={saving}
        >
          {!onCancel && <Plus data-icon="inline-start" />}
          {submit}
        </Button>
        {onCancel && (
          <Button type="button" variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
        )}
      </div>
      {error && (
        <p id={errorId} role="alert" className="m-0 text-xs text-destructive">
          {error}
        </p>
      )}
    </form>
  )
}

// Opens a rename form in place of a name, and gives focus back to the button that opened it.
function useRename() {
  const [renaming, setRenaming] = useState(false)
  const button = useRef<HTMLButtonElement>(null)
  return {
    renaming,
    button,
    open: () => setRenaming(true),
    close: () => {
      flushSync(() => setRenaming(false))
      button.current?.focus()
    },
  }
}

function TaskRow({
  task,
  owner,
  readOnly,
  onEdit,
  onToggle,
}: {
  task: Task
  owner: boolean
  readOnly: boolean
  onEdit: Actions["editTask"]
  onToggle: (task: Task) => void
}) {
  const { renaming, button, open, close } = useRename()
  const name = taskName(task.name)
  if (renaming)
    return (
      <TableRow>
        <TableCell colSpan={2}>
          <NameForm
            label="Task name"
            submit="Save"
            initial={task.name}
            onSave={async (value) => {
              await onEdit(task, { name: value })
              close()
            }}
            onCancel={close}
          />
        </TableCell>
      </TableRow>
    )
  return (
    <TableRow>
      <TableCell
        className={`w-full wrap-anywhere whitespace-normal ${task.archived ? "text-muted-foreground line-through" : ""}`}
      >
        {name}
      </TableCell>
      <TableCell className="text-right">
        {!readOnly && (
          <span className="inline-flex gap-1">
            {owner && !task.archived && (
              <Button
                ref={button}
                variant="ghost"
                size="icon"
                aria-label={`Rename ${name}`}
                title="Rename"
                onClick={open}
              >
                <PencilSimple />
              </Button>
            )}
            {(owner || !task.archived) && (
              <Button
                variant="ghost"
                aria-label={`${task.archived ? "Reopen" : "Complete"} ${name}`}
                onClick={() => onToggle(task)}
              >
                {task.archived ? (
                  <ArrowCounterClockwise data-icon="inline-start" />
                ) : (
                  <Check data-icon="inline-start" />
                )}
                {task.archived ? "Reopen" : "Complete"}
              </Button>
            )}
          </span>
        )}
      </TableCell>
    </TableRow>
  )
}

function ProjectCard({
  project,
  owner,
  addTask,
  editProject,
  editTask,
}: { project: Project; owner: boolean } & Actions) {
  const { renaming, button, open, close } = useRename()
  const [showCompleted, setShowCompleted] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const heading = useRef<HTMLHeadingElement>(null)
  const { open: openTasks, archived: completed } = split(project.tasks)
  const rows = showCompleted ? [...openTasks, ...completed] : openTasks

  async function run(action: () => Promise<void>) {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      await action()
    } catch (e) {
      setError(reason(e))
    } finally {
      setBusy(false)
    }
  }

  const toggleTask = (task: Task) =>
    run(async () => {
      await editTask(task, { archived: !task.archived })
      // The row moves away with its button, so keyboard focus goes to the card's title.
      heading.current?.focus()
    })

  return (
    <Card>
      <CardHeader>
        {renaming ? (
          <NameForm
            label="Project name"
            submit="Save"
            initial={project.name}
            onSave={async (name) => {
              await editProject(project, { name })
              close()
            }}
            onCancel={close}
          />
        ) : (
          <>
            <CardTitle>
              <h2
                ref={heading}
                tabIndex={-1}
                className="m-0 wrap-anywhere outline-none"
              >
                {project.name}
              </h2>
            </CardTitle>
            <CardDescription>
              {project.archived
                ? "Archived, hidden in the desktop app"
                : count(openTasks.length, "open task")}
            </CardDescription>
            {owner && (
              <CardAction className="flex gap-1">
                {!project.archived && (
                  <Button
                    ref={button}
                    variant="ghost"
                    size="icon"
                    aria-label={`Rename ${project.name}`}
                    title="Rename"
                    onClick={open}
                  >
                    <PencilSimple />
                  </Button>
                )}
                <Button
                  variant="ghost"
                  disabled={busy}
                  aria-label={`${project.archived ? "Bring back" : "Archive"} ${project.name}`}
                  onClick={() =>
                    run(() =>
                      editProject(project, { archived: !project.archived })
                    )
                  }
                >
                  {project.archived ? (
                    <ArrowCounterClockwise data-icon="inline-start" />
                  ) : (
                    <Archive data-icon="inline-start" />
                  )}
                  {project.archived ? "Bring back" : "Archive"}
                </Button>
              </CardAction>
            )}
          </>
        )}
      </CardHeader>
      {error && (
        <p role="alert" className="m-0 px-4 text-xs text-destructive">
          {error}
        </p>
      )}
      <CardContent className="px-0">
        {rows.length === 0 ? (
          <p className="m-0 px-4 py-2 text-xs text-muted-foreground">
            {completed.length ? "No open tasks." : "No tasks yet."}
          </p>
        ) : (
          <Table className="[&_td:first-child]:pl-4 [&_td:last-child]:pr-4 [&_th:first-child]:pl-4 [&_th:last-child]:pr-4">
            <TableHeader className="sr-only">
              <TableRow>
                <TableHead>Task</TableHead>
                <TableHead>Actions</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((task) => (
                <TaskRow
                  key={task.id}
                  task={task}
                  owner={owner}
                  readOnly={project.archived}
                  onEdit={editTask}
                  onToggle={toggleTask}
                />
              ))}
            </TableBody>
          </Table>
        )}
      </CardContent>
      {(completed.length > 0 || !project.archived) && (
        <CardContent className="flex flex-col items-start gap-3">
          {completed.length > 0 && (
            <Button
              variant="ghost"
              className="-ml-2 text-muted-foreground"
              aria-expanded={showCompleted}
              onClick={() => setShowCompleted(!showCompleted)}
            >
              {showCompleted ? <CaretDown /> : <CaretRight />}
              {completed.length} completed
            </Button>
          )}
          {!project.archived && (
            <div className="flex w-full">
              <NameForm
                label={`New task in ${project.name}`}
                submit="Add task"
                onSave={(name) => addTask(project, name)}
              />
            </div>
          )}
        </CardContent>
      )}
    </Card>
  )
}

export function ProjectsPage() {
  const [data, setData] = useState<ProjectsData | null>(null)
  const [failed, setFailed] = useState(false)
  const [showArchived, setShowArchived] = useState(false)
  const [status, setStatus] = useState("")
  const title = useRef<HTMLHeadingElement>(null)

  useEffect(() => {
    request<ProjectsData>("GET", "projects")
      .then(setData)
      .catch(() => setFailed(true))
  }, [])

  if (!data)
    return (
      <main
        className="grid min-h-svh place-items-center text-xs text-muted-foreground"
        aria-busy={!failed}
      >
        {failed
          ? "The Projects page could not load. Reload the page to try again."
          : "Loading…"}
      </main>
    )

  const owner = data.me.role === "owner"
  const { open, archived } = split(data.projects)

  const update = (change: (projects: Project[]) => Project[]) =>
    setData((d) => d && { ...d, projects: change(d.projects) })

  async function createProject(name: string) {
    const saved = await request<Project>("POST", "projects", { name })
    update((projects) => withProject(projects, saved))
    setStatus(`${saved.name} created.`)
  }

  const actions: Actions = {
    addTask: async (project, name) => {
      const saved = await request<Task>(
        "POST",
        `projects/${project.id}/tasks`,
        {
          name,
        }
      )
      update((projects) => withTask(projects, saved))
      setStatus(`${taskName(saved.name)} added.`)
    },
    editProject: async (project, changes) => {
      const saved = await request<Project>(
        "PATCH",
        `projects/${project.id}`,
        changes
      )
      update((projects) => withProject(projects, saved))
      if (changes.archived === undefined) {
        setStatus(`Renamed to ${saved.name}.`)
        return
      }
      setStatus(`${saved.name} ${saved.archived ? "archived" : "is back"}.`)
      // The card moves to the other list with its button, so keyboard focus goes to the page title.
      title.current?.focus()
    },
    editTask: async (task, changes) => {
      const saved = await request<Task>("PATCH", `tasks/${task.id}`, changes)
      update((projects) => withTask(projects, saved))
      const name = taskName(saved.name)
      setStatus(
        changes.archived === undefined
          ? `Renamed to ${name}.`
          : `${name} ${saved.archived ? "completed" : "reopened"}.`
      )
    },
  }

  const cards = (projects: Project[]) => (
    <div className="grid items-start gap-4 lg:grid-cols-2">
      {projects.map((project) => (
        <ProjectCard
          key={project.id}
          project={project}
          owner={owner}
          {...actions}
        />
      ))}
    </div>
  )

  return (
    <Shell me={data.me} page="Projects">
      <header className="flex flex-col gap-1">
        <h1
          ref={title}
          tabIndex={-1}
          className="m-0 text-2xl font-semibold outline-none"
        >
          Projects
        </h1>
        <p className="m-0 text-sm text-muted-foreground">
          Time is tracked on the tasks of these projects in the desktop app
        </p>
        <p role="status" className="sr-only">
          {status}
        </p>
      </header>
      {owner && (
        <div className="flex max-w-md">
          <NameForm
            label="New project name"
            submit="Create project"
            onSave={createProject}
          />
        </div>
      )}
      {open.length > 0 ? (
        cards(open)
      ) : (
        <Card>
          <CardContent>
            <p className="m-0 py-6 text-center text-xs text-muted-foreground">
              {archived.length > 0
                ? "No open projects."
                : owner
                  ? "No projects yet. Create the first one above, then add its tasks."
                  : "No projects yet. They show here once the Owner creates them."}
            </p>
          </CardContent>
        </Card>
      )}
      {archived.length > 0 && (
        <>
          <Button
            variant="ghost"
            className="self-start text-muted-foreground"
            aria-expanded={showArchived}
            onClick={() => setShowArchived(!showArchived)}
          >
            {showArchived ? <CaretDown /> : <CaretRight />}
            {archived.length} archived
          </Button>
          {showArchived && cards(archived)}
        </>
      )}
    </Shell>
  )
}
