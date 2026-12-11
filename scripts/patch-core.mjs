#!/usr/bin/env node
import { cpSync, existsSync, readFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const root = join(dirname(fileURLToPath(import.meta.url)), "..")
const corePackage = join(root, "node_modules", "@opencode", "core", "package.json")
const patch = join(root, "vendor", "core-patch", "dist")

if (!existsSync(corePackage)) {
  console.error("patch-core: @opencode/core is not installed; run npm install first")
  process.exit(1)
}

const { version } = JSON.parse(readFileSync(corePackage, "utf8"))
if (version !== "2.5.1") {
  console.error(`patch-core: expected @opencode/core@2.5.1, found ${version}`)
  console.error("patch-core: regenerate vendor/core-patch with npm run vendor:core")
  process.exit(1)
}

cpSync(patch, join(root, "node_modules", "@opencode", "core", "dist"), {
  recursive: true,
  force: true,
})
console.log("patch-core: applied lean child graph to @opencode/core@2.5.1")
