#!/usr/bin/env node
import { spawn } from "node:child_process"
import { fileURLToPath } from "node:url"
import { existsSync } from "node:fs"

const dist = fileURLToPath(new URL("../dist/main.js", import.meta.url))
const source = fileURLToPath(new URL("../src/main.ts", import.meta.url))
const built = existsSync(dist)
const entry = built ? dist : source
const args = built ? [entry] : ["--import", "tsx", entry]
const child = spawn(process.execPath, [...args, ...process.argv.slice(2)], {
  stdio: "inherit",
  env: process.env,
})

child.on("exit", (code, signal) => {
  if (signal) process.kill(process.pid, signal)
  else process.exit(code ?? 0)
})
