#!/usr/bin/env node
import { execFileSync } from "node:child_process"
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync, cpSync, mkdirSync } from "node:fs"
import { tmpdir } from "node:os"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const VERSION = "2.5.1"
const root = join(dirname(fileURLToPath(import.meta.url)), "..")
const out = join(root, "vendor", "core-patch", "dist")
const tmp = mkdtempSync(join(tmpdir(), "harsnake-core-patch-"))
const npm = process.platform === "win32" ? "npm.cmd" : "npm"

function replace(path, from, to) {
  const source = readFileSync(path, "utf8")
  if (!source.includes(from)) throw new Error(`patch target not found in ${path}: ${from.slice(0, 60)}`)
  writeFileSync(path, source.replace(from, to))
}

try {
  execFileSync(npm, ["pack", `@opencode/core@${VERSION}`, "--silent"], { cwd: tmp, stdio: "pipe" })
  const tarball = readdirSync(tmp).find((file) => file.endsWith(".tgz"))
  if (!tarball) throw new Error("npm pack did not produce a tarball")
  execFileSync("tar", ["-xzf", join(tmp, tarball)], { cwd: tmp, stdio: "pipe" })

  const dist = join(tmp, "package", "dist")
  const chunk = join(dist, "chunks", "project-xv73gy7z.js")
  replace(
    chunk,
    "function buildLocationServiceMap2(replacements = []) {",
    "function buildLocationServiceMap2(replacements = [], childReplacements = []) {",
  )
  replace(
    chunk,
    "return Effect.map(Effect.promise(loadInstance), ({ layer }) => layer(key.ref, { host: resolved }));",
    "return Effect.map(Effect.promise(loadInstance), ({ layer }) => layer(key.ref, { host: resolved, replacements: childReplacements }));",
  )
  const builder = join(dist, "effect", "app-node-builder.js")
  replace(builder, "function build(root, replacements = []) {", "function build(root, replacements = [], childReplacements = []) {")
  replace(builder, "buildLocationServiceMap2(bindings)", "buildLocationServiceMap2(bindings, childReplacements)")

  replace(
    join(dist, "types", "effect", "app-node-builder.d.ts"),
    "export declare function build<A, E>(root: LayerNode.Graph<A, E>, replacements?: LayerNode.Replacements): Layer.Layer<A, E, never>;",
    "export declare function build<A, E>(root: LayerNode.Graph<A, E>, replacements?: LayerNode.Replacements, childReplacements?: LayerNode.Replacements): Layer.Layer<A, E, never>;",
  )
  replace(
    join(dist, "types", "location-services.d.ts"),
    "export declare function buildLocationServiceMap(replacements?: LayerNode.Replacements): Layer.Layer<LocationServiceMap.Service>;",
    "export declare function buildLocationServiceMap(replacements?: LayerNode.Replacements, childReplacements?: LayerNode.Replacements): Layer.Layer<LocationServiceMap.Service>;",
  )

  rmSync(out, { recursive: true, force: true })
  mkdirSync(out, { recursive: true })
  for (const file of [
    "chunks/project-xv73gy7z.js",
    "effect/app-node-builder.js",
    "types/effect/app-node-builder.d.ts",
    "types/location-services.d.ts",
  ]) {
    cpSync(join(dist, file), join(out, file), { recursive: true })
  }
  console.log(`vendor-core: wrote patched @opencode/core@${VERSION} files to vendor/core-patch`)
} finally {
  rmSync(tmp, { recursive: true, force: true })
}
