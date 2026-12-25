import { useEffect, useId, useRef, useState } from "react"
import { flushSync } from "react-dom"
import {
  CaretDown,
  CaretRight,
  UserMinus,
  UserPlus,
} from "@phosphor-icons/react"

import { Shell } from "@/components/shell"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Card,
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
import {
  emailError,
  emailTaken,
  passwordError,
  splitMembers,
  withMember,
  withRemoved,
  type Member,
  type MembersData,
} from "@/lib/members"
import { request, RequestError } from "@/lib/projects"

const reason = (e: unknown) => (e instanceof Error ? e.message : String(e))

function RestoreHint({ email }: { email: string }) {
  return (
    <>
      Whoever administers the server can let them back in with{" "}
      <code className="font-mono wrap-anywhere">
        uv run python -m app.cli restore-member --email {email}
      </code>
    </>
  )
}

function AddMember({
  members,
  onAdd,
}: {
  members: Member[]
  onAdd: (email: string, password: string) => Promise<void>
}) {
  const [email, setEmail] = useState("")
  const [password, setPassword] = useState("")
  const [shown, setShown] = useState(false)
  const [saving, setSaving] = useState(false)
  const [emailProblem, setEmailProblem] = useState<React.ReactNode>(null)
  const [passwordProblem, setPasswordProblem] = useState<string | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const emailInput = useRef<HTMLInputElement>(null)
  const passwordInput = useRef<HTMLInputElement>(null)
  const id = useId()

  async function save(event: React.FormEvent) {
    event.preventDefault()
    if (saving) return
    const badEmail = emailError(email)
    const badPassword = passwordError(password)
    setEmailProblem(badEmail)
    setPasswordProblem(badPassword)
    setFailure(null)
    if (badEmail) return emailInput.current?.focus()
    if (badPassword) return passwordInput.current?.focus()
    setSaving(true)
    try {
      await onAdd(email, password)
      setEmail("")
      setPassword("")
      setShown(false)
      emailInput.current?.focus()
    } catch (e) {
      if (e instanceof RequestError && e.status === 409) {
        const taken = emailTaken(email, members)
        setEmailProblem(
          <>
            {taken.text}
            {taken.removed && (
              <>
                {" "}
                <RestoreHint email={email.trim().toLowerCase()} />
              </>
            )}
          </>
        )
        emailInput.current?.focus()
      } else setFailure(reason(e))
    } finally {
      setSaving(false)
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>
          <h2 className="m-0">Add a Member</h2>
        </CardTitle>
        <CardDescription>
          They log in here and in the desktop app with this email and password.
          hivetime sends no email, so give them the password yourself.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form
          onSubmit={save}
          noValidate
          className="flex flex-wrap items-start gap-3"
        >
          <div className="flex min-w-56 flex-1 flex-col gap-1">
            <label htmlFor={`${id}-email`} className="text-xs">
              Email
            </label>
            <Input
              id={`${id}-email`}
              ref={emailInput}
              type="email"
              value={email}
              onChange={(e) => {
                setEmail(e.target.value)
                setEmailProblem(null)
              }}
              aria-invalid={emailProblem !== null}
              aria-describedby={emailProblem ? `${id}-email-error` : undefined}
              autoComplete="off"
            />
            {emailProblem && (
              <p
                id={`${id}-email-error`}
                role="alert"
                className="m-0 text-xs text-destructive"
              >
                {emailProblem}
              </p>
            )}
          </div>
          <div className="flex min-w-56 flex-1 flex-col gap-1">
            <label htmlFor={`${id}-password`} className="text-xs">
              Initial password
            </label>
            <div className="flex gap-2">
              <Input
                id={`${id}-password`}
                ref={passwordInput}
                type={shown ? "text" : "password"}
                value={password}
                onChange={(e) => {
                  setPassword(e.target.value)
                  setPasswordProblem(null)
                }}
                aria-invalid={passwordProblem !== null}
                aria-describedby={`${id}-password-note`}
                autoComplete="new-password"
              />
              <Button
                type="button"
                variant="ghost"
                aria-label={shown ? "Hide password" : "Show password"}
                onClick={() => setShown(!shown)}
              >
                {shown ? "Hide" : "Show"}
              </Button>
            </div>
            <p
              id={`${id}-password-note`}
              role={passwordProblem ? "alert" : undefined}
              className={`m-0 text-xs ${passwordProblem ? "text-destructive" : "text-muted-foreground"}`}
            >
              {passwordProblem ?? "8 to 128 characters"}
            </p>
          </div>
          <Button type="submit" disabled={saving} className="mt-5">
            <UserPlus data-icon="inline-start" />
            Add Member
          </Button>
        </form>
        {failure && (
          <p role="alert" className="m-0 mt-2 text-xs text-destructive">
            {failure}
          </p>
        )}
      </CardContent>
    </Card>
  )
}

function MemberRow({
  member,
  self,
  onRemove,
}: {
  member: Member
  self: boolean
  onRemove: (member: Member) => Promise<void>
}) {
  const [confirming, setConfirming] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const button = useRef<HTMLButtonElement>(null)
  const id = useId()

  function close() {
    flushSync(() => {
      setConfirming(false)
      setError(null)
    })
    button.current?.focus()
  }

  async function remove() {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      await onRemove(member)
    } catch (e) {
      setError(reason(e))
      setBusy(false)
    }
  }

  if (confirming)
    return (
      <TableRow>
        <TableCell colSpan={3} className="whitespace-normal">
          <div
            role="group"
            aria-labelledby={`${id}-title`}
            onKeyDown={(e) => e.key === "Escape" && !busy && close()}
            className="flex flex-col items-start gap-2 py-1"
          >
            <p id={`${id}-title`} className="m-0 font-medium wrap-anywhere">
              Remove {member.email}?
            </p>
            <p id={`${id}-text`} className="m-0 text-muted-foreground">
              Their login ends at once, here and in the desktop app. Their
              tracked hours stay in reports, marked “(removed)”. Time their
              desktop app has not uploaded yet will not arrive. You cannot undo
              this on the web.
            </p>
            {error && (
              <p role="alert" className="m-0 text-destructive">
                {error}
              </p>
            )}
            <span className="flex flex-wrap gap-2">
              <Button
                variant="destructive"
                disabled={busy}
                aria-describedby={`${id}-text`}
                onClick={remove}
                className="max-w-full"
              >
                <UserMinus data-icon="inline-start" />
                <span className="truncate">Remove {member.email}</span>
              </Button>
              {/* Focus starts on the way out, so Enter pressed twice removes no one. */}
              <Button
                variant="outline"
                autoFocus
                disabled={busy}
                aria-describedby={`${id}-text`}
                onClick={close}
              >
                Cancel
              </Button>
            </span>
          </div>
        </TableCell>
      </TableRow>
    )

  return (
    <TableRow>
      <TableCell className="w-full wrap-anywhere whitespace-normal">
        {member.email}
        {self && <span className="text-muted-foreground"> (you)</span>}
      </TableCell>
      <TableCell>
        <Badge variant="outline">
          {member.role === "owner" ? "Owner" : "Member"}
        </Badge>
      </TableCell>
      <TableCell className="text-right">
        {!self && (
          <Button
            ref={button}
            variant="ghost"
            aria-label={`Remove ${member.email}`}
            onClick={() => setConfirming(true)}
          >
            <UserMinus data-icon="inline-start" />
            Remove
          </Button>
        )}
      </TableCell>
    </TableRow>
  )
}

export function MembersPage() {
  const [data, setData] = useState<MembersData | null>(null)
  const [failed, setFailed] = useState<"refused" | "error" | null>(null)
  const [showRemoved, setShowRemoved] = useState(false)
  const [status, setStatus] = useState("")
  const title = useRef<HTMLHeadingElement>(null)

  useEffect(() => {
    request<MembersData>("GET", "members")
      .then(setData)
      .catch((e) =>
        setFailed(
          e instanceof RequestError && e.status === 403 ? "refused" : "error"
        )
      )
  }, [])

  if (!data)
    return (
      <main
        className="grid min-h-svh place-items-center text-xs text-muted-foreground"
        aria-busy={!failed}
      >
        {failed === "refused" ? (
          <p className="m-0">
            Only the Owner can open the Members page.{" "}
            <a
              href="/dashboard"
              className="text-primary underline-offset-4 hover:underline"
            >
              Go to the Dashboard
            </a>
          </p>
        ) : failed ? (
          "The Members page could not load. Reload the page to try again."
        ) : (
          "Loading…"
        )}
      </main>
    )

  const { active, removed } = splitMembers(data.members)

  const update = (change: (members: Member[]) => Member[]) =>
    setData((d) => d && { ...d, members: change(d.members) })

  async function add(email: string, password: string) {
    setStatus("")
    const added = await request<Member>("POST", "members", { email, password })
    update((members) => withMember(members, added))
    setStatus(`${added.email} added. They can log in now.`)
  }

  async function remove(member: Member) {
    setStatus("")
    await request<null>("DELETE", `members/${member.id}`)
    update((members) => withRemoved(members, member.id))
    setStatus(`${member.email} removed. Their hours stay in reports.`)
    // The row moves to the removed list with its buttons, so keyboard focus goes to the page title.
    title.current?.focus()
  }

  return (
    <Shell me={data.me} page="Members">
      <header className="flex flex-col gap-1">
        <h1
          ref={title}
          tabIndex={-1}
          className="m-0 text-2xl font-semibold outline-none"
        >
          Members
        </h1>
        <p className="m-0 text-sm text-muted-foreground">
          The people of {data.me.organization}. Members track time and see only
          their own; the Owner sees everyone&apos;s.
        </p>
        <p role="status" className="m-0 min-h-4 text-xs text-primary">
          {status}
        </p>
      </header>
      <AddMember members={data.members} onAdd={add} />
      <Card>
        <CardHeader>
          <CardTitle>
            <h2 className="m-0">People</h2>
          </CardTitle>
          <CardDescription>
            Removing someone ends their login and keeps their hours
          </CardDescription>
        </CardHeader>
        <CardContent className="px-0">
          <Table className="[&_td:first-child]:pl-4 [&_td:last-child]:pr-4 [&_th:first-child]:pl-4 [&_th:last-child]:pr-4">
            <TableHeader>
              <TableRow>
                <TableHead>Email</TableHead>
                <TableHead>Role</TableHead>
                <TableHead>
                  <span className="sr-only">Actions</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {active.map((member) => (
                <MemberRow
                  key={member.id}
                  member={member}
                  self={member.id === data.me.id}
                  onRemove={remove}
                />
              ))}
            </TableBody>
          </Table>
        </CardContent>
        {removed.length > 0 && (
          <CardContent className="flex flex-col items-start gap-2">
            <Button
              variant="ghost"
              className="-ml-2 text-muted-foreground"
              aria-expanded={showRemoved}
              onClick={() => setShowRemoved(!showRemoved)}
            >
              {showRemoved ? <CaretDown /> : <CaretRight />}
              {removed.length} removed
            </Button>
            {showRemoved && (
              <>
                <ul className="m-0 flex list-none flex-col gap-1 p-0 text-xs text-muted-foreground">
                  {removed.map((member) => (
                    <li key={member.id} className="wrap-anywhere">
                      {member.email} (removed)
                    </li>
                  ))}
                </ul>
                <p className="m-0 text-xs text-muted-foreground">
                  <RestoreHint email="THEIR_EMAIL" />
                </p>
              </>
            )}
          </CardContent>
        )}
      </Card>
    </Shell>
  )
}
