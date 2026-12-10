# SDK embarqué et ACP

## 1. `@opencode/sdk`

Le SDK permet d'héberger OpenCode **dans le processus appelant**, sans listener HTTP : le routeur du serveur est monté en mémoire.

```ts
import { OpenCode } from "@opencode/sdk"

await using opencode = await OpenCode.create()
const session = await opencode.sessions.create({
  location: { directory: "/workspace" },
})
```

### Entrées

- `.` : API Promise ;
- `./effect` : API Effect ;
- `./environment` / `./environment/effect` ;
- `./workerd` / `./workerd/effect`.

### API

`OpenCode.create(options)` retourne un hôte :

- `sessions` (alias `session` déprécié) ;
- `events` (alias `event` déprécié) ;
- `plugin(plugin)` ;
- `close()` et `Symbol.asyncDispose`.

Les valeurs, erreurs, options de requête et streams `AsyncIterable` sont les mêmes que `@opencode/client`.

### Options

| Option | Effet |
| --- | --- |
| `plugins` | plugins Promise importés |
| `instances` | configuration de plugins par clé de session |
| `database.path` | base persistante (défaut `:memory:`) |
| `log` | logs structurés (silencieux par défaut) |
| `workspaceProviders` | fournisseurs de workspaces |

### Instances par session

`instances` permet à des sessions d'un même répertoire d'utiliser des plugins différents :

```ts
await OpenCode.create({
  database: { path: "./sessions.db" },
  instances: {
    key: (session) => session.metadata.threadID,
    configure: async (threadID) => ({ plugins: [slackPlugin(await threads.get(threadID))] }),
  },
})
```

Règles :

- `key` est **synchrone** et ne doit pas initialiser de plugins ;
- `configure` s'exécute au **cache miss**, pas à chaque prompt ;
- même clé + même Location = une instance ;
- des répertoires/workspaces différents = des instances distinctes ;
- une erreur de configuration bloque l'acquisition de capacités, sans fallback ;
- une requête ultérieure peut réessayer ;
- **ce n'est pas une frontière d'autorisation ou d'isolation de stockage** ;
- après redémarrage, l'instance est reconstruite depuis les métadonnées de session.

### Workerd

```ts
import { OpenCodeWorkerd } from "@opencode/sdk/workerd"

export class OpenCodeDO {
  private readonly opencode = state.blockConcurrencyWhile(() =>
    OpenCodeWorkerd.create({ storage: state.storage, config: { default_agent: "build" }, plugins: [myPlugin] })
  )
  async fetch() { return Response.json(await (await this.opencode).server.info()) }
  async alarm() { await (await this.opencode).alarm() }
}
```

- garder **un seul hôte** par Durable Object ;
- `blockConcurrencyWhile` garantit que l'hôte est prêt avant les requêtes ;
- stockage injecté ;
- `alarm()` à transmettre ;
- plugins bundlés avec le Worker.

### Effect

`@opencode/sdk/effect` expose la même API en Effect, avec `OpenCode.create`/`OpenCode.layer` et des `configure` pouvant requérir des services.

### Fermeture

`close()` libère :

- routes et services de Location ;
- fibers ;
- plugins scopés ;
- base éventuelle.

### Build

`packages/sdk/script/build.ts` :

1. `tsc -p tsconfig.build.json` (déclarations) ;
2. `Bun.build` ESM, `target: node`, `packages: external`, splitting.

Attention : `script/sdk-docs.ts` ne documente **pas** `@opencode/sdk` ; il vérifie les JSDoc des plugins GUI. La doc publique du SDK est dans `services/site/src/docs/content/build/sdk/`.

## 2. ACP (Agent Client Protocol)

ACP permet à un éditeur (Zed, etc.) de piloter OpenCode comme un agent.

### Commande

```bash
opencode acp
opencode acp --login
```

- démarre un serveur standalone ;
- parle ACP en **NDJSON** sur stdin/stdout ;
- `--login` exécute `auth login` au lieu du serveur ;
- `OPENCODE_CLIENT=acp` ;
- limite de message `MessageTooLargeError` ;
- sortie directe (`process.exit`) pour ne pas attendre le shutdown gracieux ;
- si le serveur meurt, un message sur stderr et code 1.

### Architecture (`packages/cli/src/acp/`)

| Fichier | Rôle |
| --- | --- |
| `agent.ts` | handlers ACP, connexion |
| `capabilities.ts` | capacités annoncées |
| `catalog.ts` | catalogue modèles/agents |
| `child.ts` | sessions enfants |
| `client.ts` | client OpenCode, classification d'erreurs |
| `compaction.ts` | compaction pendant un turn |
| `config-option.ts` | options de config |
| `connection.ts` | réponses, ids, erreurs |
| `content.ts` | conversion de contenu |
| `directories.ts` | répertoires |
| `elicitation.ts` | questions à l'utilisateur |
| `error.ts` | erreurs ACP |
| `permission.ts` | permissions |
| `prompt.ts` | prompt |
| `replay.ts` | replay |
| `service.ts` | service principal |
| `sessions.ts` | gestion des sessions |
| `tool.ts` | outils |
| `translate.ts` | traduction des événements |
| `turn.ts` | déroulement d'un turn |

### Méthodes

Requêtes : `initialize`, `authenticate`, `session/new`, `session/load`, `session/list`, `session/delete`, `session/resume`, `session/close`, `session/fork`, `session/set_config_option`, `session/set_mode`, `session/prompt`.

Notifications : `session/cancel`, `_session/steering`.

### Déroulement d'un turn

1. l'éditeur envoie `session/prompt` ;
2. ACP crée/reprend une session OpenCode ;
3. les événements serveur sont traduits en notifications ACP (texte, raisonnement, outils, permissions) ;
4. les permissions/questions sont relayées à l'éditeur ;
5. le résultat final est renvoyé ;
6. `session/cancel` interrompt.

### Capacités

`capabilities.ts` annonce :

- prompts ;
- sessions ;
- modèles ;
- modes ;
- permissions ;
- élicitations ;
- replay/steering (selon版本).

Un éditeur qui ne supporte pas une capacité ne la reçoit pas.

### Sécurité

- ACP hérite des permissions OpenCode ;
- l'éditeur est un client de confiance ;
- les secrets ne transitent pas dans les notifications ;
- une permission refusée termine le tool call, pas la session.

## 3. Quand utiliser quoi

| Besoin | Solution |
| --- | --- |
| intégrer OpenCode dans une app Node/Bun | `@opencode/sdk` |
| intégrer dans un Worker Cloudflare | `@opencode/sdk/workerd` |
| piloter depuis un éditeur | `opencode acp` |
| automatiser en ligne de commande | `opencode run` / `opencode api` |
| interface complète | TUI, app web, desktop |

## 4. Fichiers de référence

- `packages/sdk/src/opencode.ts`, `internal/host.ts`, `internal/promise.ts`, `internal/workerd.ts`, `README.md`, `packages/sdk/script/build.ts`.
- `packages/cli/src/acp/`, `commands/handlers/acp.ts`.
- `packages/client/src/` (mêmes valeurs/erreurs).
- `services/site/src/docs/content/build/sdk/`.
