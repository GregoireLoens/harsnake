# Flux : outil et permission

## 1. Déclenchement

Un outil est appelé dans deux contextes :

- **direct** : le provider renvoie un `tool-call`, le runner l'exécute ;
- **Code Mode** : un script appelle un outil du catalogue.

Dans les deux cas, le registre applique :

1. résolution du nom ;
2. décodage de l'input ;
3. hooks `execute.before` ;
4. policy de permission ;
5. demande éventuelle à l'utilisateur ;
6. exécution ;
7. normalisation/troncature ;
8. projection ;
9. hooks `execute.after`.

## 2. Résolution et décodage

- le nom effectif est normalisé (caractères non supportés → `_`) ;
- `execute` est réservé au Code Mode ;
- un input invalide produit un résultat d'erreur lisible par le modèle ;
- un outil inconnu produit une erreur, pas un crash.

## 3. Policy

`PermissionPolicy.evaluate(policy, action, resource)` :

- combine config, agent, session, approbations ;
- applique les règles dans l'ordre, dernière correspondance ;
- `deny` l'emporte ;
- `ask` est le défaut.

Exemples :

| Outil | Action | Ressource |
| --- | --- | --- |
| `read` | `read` | chemin |
| `write`/`edit` | `edit` | chemin |
| `shell` | `shell` | commande |
| `subagent` | `task` | description/agent |
| `webfetch` | `webfetch` | URL |
| `mcp` | `mcp` | serveur/outil |
| `skill` | `skill` | skill ID |

Un chemin hors Location ajoute `external_directory`.

## 4. Demande

Si `ask` :

1. `Permission.ask` crée une requête `per_...` ;
2. `permission.asked` est publié ;
3. l'UI affiche la demande :
   - action ;
   - ressources ;
   - source (message, callID) ;
   - options `once`/`always`/`reject` ;
4. l'utilisateur répond ;
5. `permission.replied` est publié ;
6. le tool call reprend ou échoue.

### `always`

- enregistre une approbation durable (`PermissionSaved`) ;
- versionnée par ressource ;
- révocable ;
- ne couvre pas les secrets (`*.env`) implicitement.

### `reject`

- le tool call retourne une erreur ;
- le modèle peut proposer une alternative ;
- la session continue.

## 5. Exécution

- `execute(input, context)` ;
- `context` contient `sessionID`, `messageID`, `callID`, `agent`, `progress`, `cancel`, `signal` ;
- les outils durables passent par `start`/`wait`/`cancel` ;
- les outils idempotents peuvent être rejoués ;
- les outils non idempotents ne le sont jamais automatiquement.

## 6. Résultat

- `Result` : contenu modèle + métadonnées ;
- `toModelOutput` sépare le résultat riche du texte envoyé ;
- `ToolOutput` tronque et stocke le fichier complet ;
- les images/PDF sont attachés ;
- `session.tool.success` ou `session.tool.failed` est publié ;
- la partie outil est projetée.

## 7. Hooks

- `execute.before` peut refuser ou modifier l'input ;
- `execute.after` observe le résultat ;
- un hook ne doit pas exécuter l'outil à la place ;
- une erreur de hook `before` rejette l'appel.

## 8. Code Mode

1. le script appelle `tools.<name>(...)` ;
2. le catalogue vérifie que l'outil est exposé ;
3. la permission est évaluée ;
4. l'outil s'exécute avec le même contexte ;
5. le résultat est sérialisé pour le script ;
6. les appels sont tracés dans `toolCalls` ;
7. les fichiers produits sont collectés.

Un outil durable dans un script peut reprendre sans rejouer.

## 9. Annulation

- `ctx.signal` est déclenché ;
- les outils coopératifs s'arrêtent ;
- les autres ont un délai de grâce (5 s) ;
- un job est annulé ;
- un résultat partiel n'est pas présenté comme complet.

## 10. Erreurs

| Cas | Résultat |
| --- | --- |
| input invalide | erreur modèle |
| permission refusée | erreur modèle |
| timeout | erreur modèle |
| annulation | interruption |
| defect | erreur interne + log |
| résultat manquant | `tool.result-missing` |

## 11. Sécurité

1. Une permission n'est pas une policy : les deux s'appliquent.
2. Un outil MCP reste soumis aux permissions.
3. Un shell via MCP reste un shell.
4. Un outil GUI n'est pas sandboxé.
5. Un secret ne doit jamais être retourné au modèle.
6. Une approbation `always` doit être révocable.

## 12. Fichiers de référence

- `packages/core/src/tool.ts`, `tool/runtime.ts`, `tool/plugin/*`.
- `packages/core/src/permission.ts`, `permission/policy.ts`, `permission/saved.ts`.
- `packages/core/src/codemode/tool.ts`.
- `packages/core/src/session/runner/step.ts`.
- `packages/schema/src/tool.ts`, `permission.ts`.
