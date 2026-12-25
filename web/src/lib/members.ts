// Shapes of GET /dashboard/data/members, the server's rules for a new Member and how answers update the list.
import type { Data } from "./dashboard"

export type Member = {
  id: number
  email: string
  role: Data["me"]["role"]
  removed: boolean
}

export type MembersData = { me: Data["me"]; members: Member[] }

const normal = (email: string) => email.trim().toLowerCase()

// The server's own rules, checked first so the message shows without a round trip.
export function emailError(email: string): string | null {
  const address = normal(email)
  if (address === "") return "Enter an email address."
  if ([...address].length > 254) return "Use at most 254 characters."
  return /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(address)
    ? null
    : "Enter a full address, like bob@example.com."
}

export function passwordError(password: string): string | null {
  const length = [...password].length
  return length < 8 || length > 128 ? "Use 8 to 128 characters." : null
}

// Why the server refused an email as taken, from what the Owner's own list says about it.
export function emailTaken(
  email: string,
  members: Member[]
): { text: string; removed: boolean } {
  const address = normal(email)
  const holder = members.find((m) => m.email === address)
  if (holder?.removed)
    return {
      text: `${address} was removed from your organization, and a removed person's email stays taken.`,
      removed: true,
    }
  return {
    text: holder
      ? `${address} is already in your organization.`
      : `${address} is already used on this server, and one email can be in only one organization.`,
    removed: false,
  }
}

export function splitMembers(members: Member[]): {
  active: Member[]
  removed: Member[]
} {
  return {
    active: members.filter((m) => !m.removed),
    removed: members.filter((m) => m.removed),
  }
}

export function withMember(members: Member[], added: Member): Member[] {
  return [...members, added]
}

export function withRemoved(members: Member[], id: number): Member[] {
  return members.map((m) => (m.id === id ? { ...m, removed: true } : m))
}
