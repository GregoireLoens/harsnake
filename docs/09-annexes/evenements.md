# Référence des événements

> Définitions observées dans `packages/schema/src/*-event.ts`. Les événements durables sont persistés et rejouables ; les éphémères ne le sont pas.

## Événements de session durables (49)

| Type |
| --- |
| `session.agent.selected` |
| `session.archived` |
| `session.compaction.ended` |
| `session.compaction.failed` |
| `session.compaction.started` |
| `session.created` |
| `session.deleted` |
| `session.execution.failed` |
| `session.execution.interrupted` |
| `session.execution.started` |
| `session.execution.succeeded` |
| `session.forked` |
| `session.inbox.cancelled` |
| `session.inbox.delivered` |
| `session.inbox.delivery.changed` |
| `session.inbox.enqueued` |
| `session.instructions.updated` |
| `session.message.content.updated` |
| `session.metadata.updated` |
| `session.model.selected` |
| `session.moved` |
| `session.permissions` |
| `session.reasoning.ended` |
| `session.reasoning.started` |
| `session.renamed` |
| `session.retry.scheduled` |
| `session.revert.cleared` |
| `session.revert.committed` |
| `session.revert.staged` |
| `session.shell.ended` |
| `session.shell.started` |
| `session.skill.activated` |
| `session.step.ended` |
| `session.step.failed` |
| `session.step.first-token` |
| `session.step.started` |
| `session.step.streamed` |
| `session.synthetic` |
| `session.text.ended` |
| `session.text.started` |
| `session.tool.called` |
| `session.tool.durable` |
| `session.tool.failed` |
| `session.tool.input.ended` |
| `session.tool.input.started` |
| `session.tool.success` |
| `session.unarchived` |
| `session.usage.recorded` |
| `session.viewed` |
## Événements de session éphémères (6)

| Type |
| --- |
| `session.compaction.delta` |
| `session.reasoning.delta` |
| `session.text.delta` |
| `session.tool.input.delta` |
| `session.tool.progress` |
| `session.usage.updated` |
## Autres domaines (23)

| Type |
| --- |
| `experimental.mcp.event` |
| `experimental.mcp.subscription.changed` |
| `global.disposed` |
| `installation.update-available` |
| `installation.updated` |
| `location.shutdown` |
| `lsp.updated` |
| `mcp.resources.changed` |
| `mcp.status.changed` |
| `mcp.tools.changed` |
| `server.connected` |
| `session.idle` |
| `session.status` |
| `tui.command.execute` |
| `tui.prompt.append` |
| `tui.session.select` |
| `tui.toast.show` |
| `vcs.branch.updated` |
| `workspace.failed` |
| `workspace.ready` |
| `workspace.status` |
| `worktree.failed` |
| `worktree.ready` |
## Notes

- Un événement durable porte `durable: { aggregateID, seq, version }`.
- `seq` est par agrégat, pas global.
- Les deltas de texte/raisonnement/outil sont éphémères ; les événements `started`/`ended` sont durables.
- `session.deleted`, `session.forked`, `session.moved` mettent à jour le routage du bus.
- `server.connected` est toujours le premier événement du flux SSE.
- La liste complète des définitions est dans `packages/schema/src/event-manifest.ts`.
