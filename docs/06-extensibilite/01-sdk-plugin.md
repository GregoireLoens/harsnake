# SDK de plugins

## 1. Paquets

| Paquet | Rôle |
| --- | --- |
| `@opencode/plugin` | contrat public des plugins (Promise et Effect) |
| `@opencode/plugin/effect` | API Effect-native |
| `@opencode/plugin/gui` | SDK des plugins GUI (voir chapitre dédié) |
| `@opencode/schema/plugin` | types `Plugin.ID`, `Info`, `State`, `Features` |

Un plugin est un module qui exporte une définition reconnue par l'hôte.

## 2. Forme d'un plugin

### Effect

```ts
import { define } from "@opencode/plugin/effect/plugin"
import { Effect, Schema } from "effect"

export const Plugin = define({
  id: "acme.example",
  effect: Effect.fn(function* (ctx) {
    yield* ctx.tool.transform((editor) =>
      editor.add({
        name: "acme_echo",
        description: "Echo a string",
        input: Schema.Struct({ text: Schema.String }),
        execute: ({ text }) => Effect.succeed({ content: [{ type: "text", text }] }),
      })
    )
  }),
})
```

### Promise

L'API Promise expose les mêmes domaines avec des fonctions async. Elle est destinée aux plugins npm simples.

## 3. Domaines

| Domaine | Capacités |
| --- | --- |
| `agent` | ajouter/modifier/supprimer des agents |
| `command` | commandes slash |
| `tool` | outils, hooks `execute.before/after` |
| `skill` | skills |
| `provider` | providers/modèles |
| `config` | lecture/transformation de config |
| `permission` | hook `evaluate`, `assert` |
| `session` | hooks `prompt`, `context`, `compaction`, `generate`, `title`, `model.request`, `http.*`, `ws.*`, `retry`, `idle` |
| `shell` | hook `create.before` |
| `push` | hook `send` |
| `aisdk` | adaptation d'un SDK provider |
| `plugin` | méta (inventaire) |

Chaque domaine est un éditeur `State.Transformable` : les changements sont atomiques et publient un événement.

## 4. Outils dans un plugin

Un outil doit :

- avoir un `name` unique et un `description` qui explique **quand** l'utiliser ;
- déclarer un `input`/`output` schématisé ;
- borner sa sortie ;
- respecter `ctx.signal` ;
- déclarer `idempotent` seulement si un replay est sûr ;
- utiliser `ToolFailure` pour les erreurs attendues.

Le registre applique les permissions, les hooks et la troncature comme pour un outil interne.

## 5. Hooks

- `execute.before` peut refuser un appel (Tool.Error) ou modifier l'input ;
- `execute.after` observe le résultat ;
- `context` peut modifier les messages envoyés au modèle ;
- `model.request` peut ajuster la requête ;
- `permission.evaluate` observe/ajuste une décision ;
- `retry` peut ajuster un délai ;
- `http.request/response` et `ws.*` permettent d'instrumenter le transport ;
- `push.send` permet d'envoyer une notification.

Les hooks non-tool ne peuvent pas échouer par typage ; une exception est un defect.

## 6. Sources et chargement

Un plugin peut être :

- un package npm (`@acme/opencode-plugin`) ;
- un fichier local dans `.opencode/plugin/` ;
- un module built-in ;
- un bundle GUI (`./gui-experimental`).

L'hôte :

1. résout le module ;
2. valide l'export ;
3. crée une génération ;
4. fournit le contexte ;
5. active ;
6. ferme l'ancienne génération.

## 7. Build

Un plugin npm typique :

```json
{
  "name": "@acme/opencode-plugin",
  "type": "module",
  "exports": {
    ".": "./dist/index.js",
    "./gui-experimental": "./dist/gui-experimental.cjs"
  }
}
```

Pour un plugin GUI, utiliser `gui()` de `@opencode/plugin/gui/vite` : bundle CommonJS unique, Solid compilé, imports dynamiques inlinés, modules hôtes externalisés.

## 8. Tests

- tester les outils sans réseau ;
- tester les hooks avec un faux contexte ;
- tester les machines à états pures ;
- vérifier les schémas d'input avec des cas limites ;
- tester la fermeture (`onCleanup`).

## 9. Distribution

- publier sur npm avec un `id` préfixé ;
- épingler les versions ;
- documenter les permissions et les effets ;
- fournir un `README` et un exemple ;
- ne pas embarquer de secrets.

## 10. Limites

- pas de sandbox : un plugin serveur a les privilèges du serveur ;
- pas d'accès direct aux credentials ;
- pas de garantie de stabilité pour les hooks expérimentaux (`experimental.*`) ;
- les bundles GUI ne sont pas isolés.

## 11. Fichiers de référence

- `packages/plugin/src/` : `promise/`, `effect/`, `gui/`.
- `packages/plugin/package.json`.
- `packages/schema/src/plugin.ts`.
- `packages/core/src/plugin/`.
- `specs/v2/catalog-config-plugin-lifecycle.md`.
