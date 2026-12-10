# Plugins internes et SDK

## 1. Un seul modèle d'extension

OpenCode utilise le **même contrat de plugin** pour :

- les plugins **internes** (dans `packages/core/src/plugin/`) ;
- les plugins **externes** installés via npm ou un chemin local ;
- les plugins de **configuration** qui alimentent la config ;
- les plugins **GUI** (chapitre séparé).

Un plugin reçoit un contexte (`ctx`) et peut :

- enregistrer des agents, commandes, outils, skills, providers, thèmes ;
- transformer la config ;
- contribuer des hooks ;
- exposer un bundle GUI (`./gui-experimental`).

## 2. Découverte et sources

`packages/core/src/plugin/` :

- `service.ts` : cycle de vie, activation, inventaire, bundles GUI ;
- `module.ts` : résolution d'un module (npm, local, built-in) ;
- `host.ts` : instanciation et fourniture du contexte ;
- `supervisor.ts` : recomposition des générations ;
- `plugin.ts` : définition d'un plugin ;
- `source-directory.ts` : sources locales `.opencode/plugin/` ;
- `update.ts` : mises à jour npm ;
- `warming.ts` : préchauffage ;
- `verbosity.ts`, `optimize.ts`, `plan.ts`, `tool-input-repair.ts` : builtins de comportement.

Les plugins peuvent venir :

1. de la config (`plugins`) ;
2. de `.opencode/plugin/` ;
3. de `~/.config/opencode/plugin/` ;
4. d'un package npm ;
5. de built-ins enregistrés par `internal.ts`.

## 3. Générations

Un plugin est chargé en **génération** :

```ts
Generation = PluginDefinition & {
  revision: string
  source?: Plugin.Source
  features?: Plugin.Features
  gui?: { file, revision, options }
}
```

- un changement de config, de version ou de bundle crée une nouvelle génération ;
- les anciennes générations sont fermées (`close`) ;
- `Plugin.activate(plugins, failures)` publie l'inventaire ;
- `awaitActivation` permet aux points d'entrée d'attendre que les plugins aient façonné les registres (agents, commandes, skills, providers) avant d'admettre du travail ;
- un plugin en échec n'empêche pas les autres de fonctionner ; il apparaît `failed` dans l'inventaire.

## 4. Hooks

`PluginHooks` expose des domaines :

| Domaine | Hooks |
| --- | --- |
| `aisdk` | `sdk`, `language` (adaptation d'un SDK provider) |
| `session` | `fork`, `prompt`, `context`, `compaction`, `generate`, `title`, `experimental.model.resolve`, `model.request`, `http.request`, `http.response`, `experimental.ws.handshake/send/receive`, `retry`, `experimental.idle` |
| `permission` | `evaluate` |
| `push` | `send` |
| `shell` | `create.before` |
| `tool` | `execute.before` (peut échouer), `execute.after` |

Règles :

- seuls les hooks déclarés sont appelés ;
- un hook `execute.before` peut refuser un appel (Tool.Error) ; il ne doit pas exécuter l'outil à la place ;
- les hooks de session peuvent modifier le contexte, la requête modèle ou la décision de retry ;
- un hook ne doit pas bloquer indéfiniment ; les timeouts du runner s'appliquent.

## 5. Plugins de configuration

`packages/core/src/config/plugin/` contient les plugins qui alimentent la config à partir de sources :

- `agent`, `command`, `formatter`, `identity`, `instruction`, `mcp`, `provider`, `reference`, `session-search`, `skill`, `skill-file`, `skill-scan`, `policy`, `observers`, `source`, `entry-observer`.

Ils écoutent les changements de fichiers et appliquent des **opérations** (`set`, `remove`, `merge`) à `ConfigPluginSource`. C'est le mécanisme qui permet à un fichier Markdown de devenir une commande ou une skill sans redémarrer.

## 6. Built-ins notables

| ID | Rôle |
| --- | --- |
| `opencode.agent` | déclare `build`, `general`, `explore`, `compaction`, `title`, `summary` |
| `opencode.command` | charge les commandes config |
| `opencode.models.dev` | intègre le catalogue models.dev |
| `opencode.provider.*` |adaptateurs providers (OpenAI, Azure, Bedrock, Vertex, Copilot, OpenRouter, Ollama, LM Studio, vLLM, etc.) |
| `opencode.vcs.git` / `opencode.vcs.hg` | providers VCS |
| `opencode.skill` | découverte de skills |
| `opencode.mcp.skill` | skills fournies par MCP |
| `opencode.prompt.identity` / `verbosity` | fragments de prompt |
| `opencode.tool.input.repair` | répare les inputs d'outils malformés |
| `opencode.plan` | mode plan |
| `opencode.goal` | objectifs |
| `opencode.home-memory` | mémoire d'accueil |
| `opencode.warming` | sessions chaudes |
| `opencode.fork-notice` | notification de fork |

## 7. Plugin externe : cycle

1. **Découverte** : config/npm/dossier.
2. **Résolution** : `module.ts` charge le module (ESM, CJS, TS via Bun).
3. **Validation** : le plugin doit exposer `id`, `setup`/`effect`, éventuellement `features`.
4. **Instanciation** : `host.ts` fournit le contexte (services, bus, config, outils…).
5. **Activation** : enregistrement des contributions, publication de l'inventaire.
6. **Exécution** : hooks et outils vivent jusqu'à la fermeture.
7. **Mise à jour** : `update.ts` vérifie npm, télécharge, valide, remplace la génération.
8. **Fermeture** : `onCleanup`, `ctx.signal`, fermeture des ressources.

## 8. Contexte d'un plugin

Le contexte expose notamment :

- `ctx.agent`, `ctx.command`, `ctx.tool`, `ctx.skill`, `ctx.provider` : éditeurs ;
- `ctx.config` : lecture/transformation ;
- `ctx.bus` : événements ;
- `ctx.http` : client HTTP ;
- `ctx.fs` : accès fichiers ;
- `ctx.log` : logs ;
- `ctx.flag` : flags ;
- `ctx.session` : lecture de sessions ;
- `ctx.storage` : stockage local ;
- `ctx.ui` (TUI) ou `ctx.layout`/`ctx.ui` (GUI) ;
- `ctx.signal` : annulation.

Un plugin doit déclarer ses lifetimes et nettoyer ce qu'il crée.

## 9. API HTTP

| Endpoint | Rôle |
| --- | --- |
| `GET /api/plugin` | inventaire, état, erreurs |
| `GET /api/plugin/gui` | bundle GUI d'un plugin |
| `POST /api/plugin/check` | vérifie une mise à jour |
| `POST /api/plugin/update` | applique une mise à jour |

Les bundles GUI sont servis séparément (voir `06-extensibilite/03-plugins-gui.md`).

## 10. Sécurité

1. Un plugin serveur s'exécute **dans le processus serveur**, sans sandbox : il a les mêmes privilèges que le serveur.
2. Un plugin npm doit être épinglé et audité ; une mise à jour automatique est un risque de supply chain.
3. Un plugin GUI n'est pas sandboxé non plus : `new Function` évalue le bundle.
4. Les plugins ne doivent pas lire les credentials sans passer par `Credential`.
5. Un hook qui échoue ne doit pas corrompre l'état ; les hooks non-tool ne peuvent pas échouer par typage.
6. Les plugins de config doivent traiter les fichiers comme non fiables.

## 11. Développer un plugin

```ts
import { define } from "@opencode/plugin/effect/plugin"

export const Plugin = define({
  id: "acme.my-plugin",
  effect: Effect.fn(function* (ctx) {
    yield* ctx.tool.transform((editor) =>
      editor.add({
        name: "acme_hello",
        description: "Say hello",
        input: Schema.Struct({ name: Schema.String }),
        execute: ({ name }) => Effect.succeed({ content: [{ type: "text", text: `Hello ${name}` }] }),
      })
    )
  }),
})
```

Checklist :

- un `id` unique et préfixé ;
- des schémas d'input stricts ;
- des sorties bornées ;
- un cleanup ;
- des tests sans réseau ;
- une policy si le plugin expose une ressource.

## 12. Fichiers de référence

- `packages/core/src/plugin/` : service, host, hooks, supervisor, internal, update, builtins.
- `packages/core/src/config/plugin/` : plugins de config.
- `packages/plugin/src/` : contrats SDK (`effect`, `promise`).
- `packages/schema/src/plugin.ts`.
- `packages/protocol/src/groups/plugin.ts`.
- `specs/v2/catalog-config-plugin-lifecycle.md`.
