# Permissions et politiques

## 2. Deux mécanismes distincts

OpenCode combine :

1. les **permissions d'outils** (`Permission`) : demander à l'utilisateur avant une action sensible (`read`, `edit`, `shell`, `task`, `webfetch`, `mcp`…) ;
2. les **policies** (`ConfigPolicy`, spec `provider-policy.md`) : décider si une ressource nommée est autorisée (`provider.use`, `tool.use`, `integration.connect`, `mcp.use`, `skill.use`, `plugin.use`, `websearch.use`) sans interaction.

Les deux sont complémentaires :

- une policy `provider.use: deny` rend un provider inutilisable même avec des credentials valides ;
- une policy `tool.use: allow` **ne dispense pas** de la permission d'outil : elle ne fait que retirer un blocage de ressource ;
- une permission `allow` ne contourne jamais une policy `deny`.

## 2. Modèle de permission

```ts
Permission.Rule = { action: string, resource: string, effect: "allow" | "deny" | "ask" }
Permission.Ruleset = Rule[]
Permission.Request = {
  id, sessionID, action, resources[], save?, metadata?, source?, message?
}
Permission.Reply = "once" | "always" | "reject"
```

- Les règles sont **ordonnées** ; la dernière correspondance gagne.
- Les ressources acceptent des motifs glob (`src/**`, `*.env`, `sudo *`).
- `once` vaut pour la requête ; `always` enregistre une approbation durable ; `reject` refuse et retourne une erreur au modèle.
- Les actions de chemin (`read`, `edit`, `external_directory`) comparent des chemins canoniques ; les autres comparent des noms/URLs.

## 3. Service `Permission`

`packages/core/src/permission.ts` expose :

| Méthode | Rôle |
| --- | --- |
| `ask(input)` | crée une requête, publie `permission.asked`, attend la réponse |
| `assert(input)` | vérifie qu'une action est autorisée, sinon erreur |
| `assertNotDenied(input)` | échoue seulement si l'action est explicitement refusée |
| `allows(input)` | booléen, sans demande |
| `reply({ requestID, reply, message? })` | répond à une requête |
| `get(id)` | lit une requête |
| `forSession(sessionID)` | requêtes d'une session |
| `list()` | toutes les requêtes en attente |
| `nested(call, parent)` | lie un appel imbriqué à son parent |
| `close` | annule les requêtes en attente à l'arrêt |

Une requête contient `source` (`tool`, `messageID`, `id`) pour que l'UI sache quel appel la motive, et éventuellement `metadata` (commande, chemins, extrait).

## 4. Flux d'une demande

```text
outil → policy.evaluate → allow  → exécution
                        → deny   → erreur immédiate
                        → ask    → Permission.ask
                                     ├── permission.asked (SSE)
                                     ├── UI TUI/web/desktop
                                     ├── reply once/always/reject
                                     ├── permission.replied
                                     └── exécution ou refus
```

- La demande est **bloquante** pour le step, mais pas pour le serveur.
- Une session interrompue annule ses demandes en attente.
- Une demande sans réponse peut expirer côté client (l'app utilise `PERMISSION_REPLY_TIMEOUT_MS = 15_000` pour l'état de response, pas pour la décision utilisateur).
- Les clients peuvent auto-approuver selon des réglages (`permissions.autoApprove`, `autoApproveProjects`) ; ce choix est local au client et doit rester visible.

## 5. Évaluation

`packages/core/src/permission/policy.ts` :

- `evaluate(policy, action, resource)` retourne la règle effective ;
- `explicitActions = ["artifact_publish"]` : actions qui ne sont jamais implicites ;
- `pathActions = ["external_directory", "read", "edit"]` : comparaison de chemins, insensible à la casse quand le système l'est ;
- `reachableEffects`, `hasDeny`, `isActionDenied`, `relevant`, `scopedRules` : helpers pour l'UI et les hooks.

La politique effective combine, dans l'ordre :

1. règles de configuration (`permissions`) ;
2. règles de l'agent (`agents.<id>.permissions`) ;
3. règles de session (`session.permissions`, posées par `setPermissions` ou une approbation `always`) ;
4. règles sauvegardées (`permission` table) ;
5. décision utilisateur du moment.

Une règle `deny` l'emporte sur `allow` ; `ask` est le défaut.

## 6. Approbations durables

`PermissionSaved` (`permission/saved.ts`) stocke les décisions `always` :

- par action et ressource ;
- avec une **version** de ressource (un fichier modifié peut invalider l'approbation) ;
- avec l'auteur et la date ;
- listables, modifiables et supprimables via `/api/permission/saved`.

Les approbations sont **scopées** : une approbation pour `src/**` ne couvre pas `~/.ssh`. Les ressources sensibles (`*.env`, clés, secrets) ne sont jamais approuvées implicitement.

## 7. Policies

`packages/schema/src/config/policy.ts` et `specs/v2/provider-policy.md` :

```jsonc
{
  "experimental": {
    "policies": [
      { "effect": "deny", "action": "provider.use", "resource": "openai" },
      { "effect": "allow", "action": "tool.use", "resource": "shell:git *" }
    ]
  }
}
```

Règles :

- les statements sont appliqués **dans l'ordre**, le dernier match gagne ;
- `deny` est prioritaire en cas d'égalité ;
- les wildcards sont supportés (`*`, `**`) ;
- les policies managées (MDM/registre) peuvent verrouiller une ressource ; les policies utilisateur ne peuvent pas les contourner ;
- `integration.use` accepte `<integration>#<account>` ;
- les anciennes formes `integration.use` préfixées `mcp:`, `skill:`, `plugin:` sont migrées vers l'action `*.use` correspondante.

## 8. Sources de règles

| Source | Portée | Exemple |
| --- | --- | --- |
| config globale | toutes les sessions | `permissions: [...]` |
| config projet | sessions du projet | `.opencode/opencode.json` |
| agent | sessions de l'agent | `agents.build.permissions` |
| session | session | `setPermissions` |
| approbation | action/ressource | `always` |
| managed policy | serveur | MDM/registre |
| plugin hook | contexte | `permission.evaluate` |

Un hook de plugin peut **observer** ou **modifier** une décision (`permission.evaluate`) ; il ne peut pas contourner une policy managée.

## 9. Actions courantes

| Action | Ressource | Déclencheur |
| --- | --- | --- |
| `read` | chemin | `read`, `glob`, `grep`, `search` |
| `edit` | chemin | `write`, `edit`, `patch` |
| `external_directory` | chemin hors Location | tout accès hors racine |
| `shell` | commande | `shell`, `execute` |
| `task` | description/agent | `subagent` |
| `webfetch` | URL | `webfetch` |
| `websearch` | requête | `websearch` |
| `mcp` | serveur/outil | appel MCP |
| `skill` | skill ID | activation |
| `question` | question | `question` |
| `artifact_publish` | artefact | publication |
| `provider.use` | provider ID | policy |
| `tool.use` | `<action>:<resource>` | policy |
| `integration.connect` | integration ID | connexion |
| `mcp.use` | serveur | policy |
| `skill.use` | skill ID | policy |
| `plugin.use` | package/chemin | policy |
| `websearch.use` | provider | policy |

## 10. Côté clients

- **TUI** : `src/routes/session/permission.tsx` affiche la demande, les ressources, la source et les choix ; `src/util/permission.ts` calcule les options.
- **App web** : `src/session/requests/permission-machine.ts` gère les décisions `once`/`always`/`reject`, un état de réponse par tentative et l'auto-approbation.
- **Desktop** : hérite de l'app ; les permissions sensibles restent visibles.
- **`opencode run`** : rejette automatiquement les permissions et les questions (mode non interactif), sauf `--auto`/`--yolo` explicite.

## 11. Sécurité

1. Ne jamais approuver `external_directory` globalement sans conscience du risque.
2. Les secrets ne doivent pas transiter par une permission : utiliser `request_secret` (write-only).
3. Une policy `deny` doit être préférée à une permission `ask` pour les ressources d'entreprise.
4. Les approbations `always` doivent être versionnées et révocables.
5. Un plugin GUI ou serveur n'est pas sandboxé : sa policy ne remplace pas la confiance qui lui est accordée.
