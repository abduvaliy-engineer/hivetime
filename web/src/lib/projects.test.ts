import { afterEach, expect, test, vi } from "vitest"

import {
  nameError,
  request,
  split,
  withProject,
  withTask,
  type Project,
  type Task,
} from "./projects"

const task = (id: number, archived = false): Task => ({
  id,
  project_id: 1,
  name: `Task ${id}`,
  archived,
})
const project = (
  id: number,
  archived = false,
  tasks: Task[] = []
): Project => ({
  id,
  name: `Project ${id}`,
  archived,
  tasks,
})

afterEach(() => vi.unstubAllGlobals())

function answer(status: number, body: unknown, redirected = false) {
  const response = new Response(
    typeof body === "string" ? body : JSON.stringify(body),
    {
      status,
      headers: {
        "content-type":
          typeof body === "string" ? "text/html" : "application/json",
      },
    }
  )
  Object.defineProperty(response, "redirected", { value: redirected })
  const fetch = vi.fn().mockResolvedValue(response)
  vi.stubGlobal("fetch", fetch)
  return fetch
}

test("a name needs 1 to 100 characters once trimmed, as on the server", () => {
  expect(nameError("  ")).toBe("Enter a name.")
  expect(nameError("x".repeat(101))).toBe("Use at most 100 characters.")
  expect(nameError(` ${"x".repeat(100)} `)).toBeNull()
  // Python counts an emoji as one character; JavaScript's length says two.
  expect(nameError("🐝".repeat(100))).toBeNull()
})

test("archived rows are split from open ones, in their own order", () => {
  expect(split([task(1), task(2, true), task(3)])).toEqual({
    open: [task(1), task(3)],
    archived: [task(2, true)],
  })
})

test("a saved project replaces the old one in place, and a new one goes last", () => {
  const renamed = { ...project(1), name: "Shop" }
  expect(withProject([project(1), project(2)], renamed)).toEqual([
    renamed,
    project(2),
  ])
  expect(withProject([project(1)], project(2))).toEqual([
    project(1),
    project(2),
  ])
})

test("a saved task changes only its own project", () => {
  const before = [project(1, false, [task(1)]), project(2)]
  expect(withTask(before, task(1, true))[0].tasks).toEqual([task(1, true)])
  expect(withTask(before, task(2))[0].tasks).toEqual([task(1), task(2)])
  expect(withTask(before, task(2))[1]).toEqual(project(2))
})

test("a write sends JSON to the cookie route and gives back what was saved", async () => {
  const fetch = answer(201, project(1))
  expect(await request("POST", "projects", { name: "Project 1" })).toEqual(
    project(1)
  )
  expect(fetch).toHaveBeenCalledWith("/dashboard/data/projects", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: '{"name":"Project 1"}',
  })
})

test("a removal answers 204 without a body, which is a success", async () => {
  const response = new Response(null, { status: 204 })
  vi.stubGlobal("fetch", vi.fn().mockResolvedValue(response))
  await expect(request("DELETE", "members/2")).resolves.toBeNull()
})

test("a refusal keeps its status, so a page can explain it", async () => {
  answer(409, { detail: "Email already registered" })
  await expect(request("POST", "members", {})).rejects.toMatchObject({
    status: 409,
    message: "Email already registered",
  })
})

test("a refused write says what the server said", async () => {
  answer(403, { detail: "Only an Owner can do this" })
  await expect(request("PATCH", "projects/1", {})).rejects.toThrow(
    "Only an Owner can do this"
  )
})

test("an answer without a plain reason gives a general message", async () => {
  answer(422, { detail: [{ msg: "too long" }] })
  await expect(request("PATCH", "tasks/1", {})).rejects.toThrow(
    "Could not save. Try again."
  )
  answer(500, "<h1>oops</h1>")
  await expect(request("PATCH", "tasks/1", {})).rejects.toThrow(
    "Could not save. Try again."
  )
})

test("no connection gives the general message", async () => {
  vi.stubGlobal("fetch", vi.fn().mockRejectedValue(new TypeError("offline")))
  await expect(request("PATCH", "tasks/1", {})).rejects.toThrow(
    "Could not save. Try again."
  )
})

test("a lost session goes to the login page", async () => {
  const location = { href: "" }
  vi.stubGlobal("window", { location })
  answer(200, "<form>", true)
  await expect(request("GET", "projects")).rejects.toThrow("Log in again.")
  expect(location.href).toBe("/login")
})
