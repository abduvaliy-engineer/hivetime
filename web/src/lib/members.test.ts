import { expect, test } from "vitest"

import {
  emailError,
  emailTaken,
  passwordError,
  splitMembers,
  withMember,
  withRemoved,
  type Member,
} from "./members"

const person = (id: number, email: string, removed = false): Member => ({
  id,
  email,
  role: id === 1 ? "owner" : "member",
  removed,
})
const ada = person(1, "ada@example.com")
const bob = person(2, "bob@example.com")
const eve = person(3, "eve@example.com", true)

test("an email needs the shape the server asks for", () => {
  expect(emailError("  ")).toBe("Enter an email address.")
  expect(emailError("bob")).toBe("Enter a full address, like bob@example.com.")
  expect(emailError("bob@example")).not.toBeNull()
  expect(emailError("b ob@example.com")).not.toBeNull()
  expect(emailError(`${"x".repeat(250)}@a.b`)).toBeNull()
  expect(emailError(`${"x".repeat(251)}@a.b`)).toBe(
    "Use at most 254 characters."
  )
  expect(emailError(" Bob@Example.com ")).toBeNull()
})

test("a password needs 8 to 128 characters, spaces counted, as on the server", () => {
  expect(passwordError("1234567")).toBe("Use 8 to 128 characters.")
  expect(passwordError(" 123456 ")).toBeNull()
  expect(passwordError("x".repeat(128))).toBeNull()
  expect(passwordError("x".repeat(129))).toBe("Use 8 to 128 characters.")
  // Python counts an emoji as one character; JavaScript's length says two.
  expect(passwordError("🐝".repeat(4))).not.toBeNull()
})

test("a used email says who holds it, and how a removed person comes back", () => {
  const people = [ada, bob, eve]
  expect(emailTaken(" BOB@example.com", people)).toEqual({
    text: "bob@example.com is already in your organization.",
    removed: false,
  })
  const removed = emailTaken("eve@example.com", people)
  expect(removed.removed).toBe(true)
  expect(removed.text).toContain("was removed")
  // Someone outside the list: another organization's person, active or removed.
  const unknown = emailTaken("zed@example.com", people)
  expect(unknown.removed).toBe(false)
  expect(unknown.text).toContain("already used on this server")
})

test("a new Member goes last and a removed one moves to the removed list", () => {
  expect(withMember([ada], bob)).toEqual([ada, bob])
  const after = withRemoved([ada, bob, eve], bob.id)
  expect(splitMembers(after)).toEqual({
    active: [ada],
    removed: [{ ...bob, removed: true }, eve],
  })
})
