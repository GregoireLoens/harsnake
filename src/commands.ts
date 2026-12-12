import { existsSync, readFileSync, readdirSync } from "node:fs"
import { homedir } from "node:os"
import { join } from "node:path"

export type Command = {
  name: string
  description: string
  agent?: string
  model?: string
  template: string
}

function parse(text: string): { meta: Record<string, string>; body: string } {
  const match = /^---\n([\s\S]*?)\n---\n?([\s\S]*)$/.exec(text)
  if (!match) return { meta: {}, body: text }
  const meta: Record<string, string> = {}
  for (const line of match[1].split("\n")) {
    const index = line.indexOf(":")
    if (index > 0) meta[line.slice(0, index).trim()] = line.slice(index + 1).trim()
  }
  return { meta, body: match[2] }
}

function load(root: string): Command[] {
  if (!existsSync(root)) return []
  return readdirSync(root, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith(".md"))
    .flatMap((entry) => {
      try {
        const { meta, body } = parse(readFileSync(join(root, entry.name), "utf8"))
        return [
          {
            name: entry.name.slice(0, -3),
            description: meta.description ?? entry.name.slice(0, -3),
            agent: meta.agent,
            model: meta.model,
            template: body,
          },
        ]
      } catch {
        return []
      }
    })
}

export function discoverCommands(cwd: string): Map<string, Command> {
  const config = process.env.XDG_CONFIG_HOME ?? join(homedir(), ".config")
  const commands = new Map<string, Command>()
  for (const command of load(join(config, "harsnake", "commands"))) commands.set(command.name, command)
  for (const command of load(join(cwd, ".harsnake", "commands"))) commands.set(command.name, command)
  return commands
}

export function renderCommand(command: Command, argumentsText: string): string {
  const parts = argumentsText.trim().split(/\s+/).filter(Boolean)
  return command.template
    .replaceAll("$ARGUMENTS", argumentsText)
    .replace(/\$(\d+)/g, (_, index: string) => parts[Number(index) - 1] ?? "")
}
