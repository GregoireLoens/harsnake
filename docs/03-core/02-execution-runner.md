# Exécution et runner

## 1. Trois couches

| Couche | Fichier | Rôle |
| --- | --- | --- |
| **Coordinateur d'exécution** | `session/execution.ts` | claim durable, reprise, interruption, routage vers l'instance |
| **Coordinateur de run** | `session/run-coordinator.ts` | sérialisation par session, doorbell, busy period |
| **Runner LLM** | `session/runner/llm.ts` | un **turn** : boucle de steps, outils, compaction, handoff |

Le runner ne décide pas *quand* exécuter : il reçoit un drain et itère jusqu'à ce que la session doive rester idle.

## 2. Claim write-ahead

Avant le premier token, `SessionExecution` écrit un **claim** dans `session_v2.time_suspended` (nom historique) dans la **même transaction** que `session.execution.started`.

```text
started event + claim  ──►  drain  ──►  terminal
                                          ├── succeeded   : claim libéré
                                          ├── failed      : claim libéré
                                          ├── interrupted (user) : claim libéré
                                          └── interrupted (shutdown) : claim conservé
```

- Un claim sans terminal est la signature d'un processus mort sans teardown (crash, SIGKILL, éviction).
- La reprise est une propriété de la **base**, pas d'un hook d'arrêt qui peut ne pas s'exécuter.
- Au démarrage, `SessionRestart` cherche les claims non terminaux et reprend les turns interrompus (`resume_attempts` est incrémenté).
- Les sous-agents sont repris par leur job parent.

Le claim n'est **pas** un verrou distribué : un seul serveur possède une base. Il ne garantit pas non plus l'exactly-once des effets externes.

## 3. Doorbell et busy period

`SessionRunCoordinator` maintient, par session :

- une **exécution** = un fiber qui draine depuis le premier `wake` jusqu'à ce que la session reste idle ;
- un **doorbell** (`pendingWake`) : un travail enregistré pendant le drain sonne et provoque un nouveau drain au lieu de terminer ;
- une `Deferred` `done` : les appelants qui rejoignent attendent la fin de l'exécution ;
- un état `stopping` et une raison d'interruption.

```text
             wake | run
     idle ──────────────► execution (un fiber)
                            drain ⟲ doorbell
                            │ exit
     doorbell quiet ◄───────┴──────► doorbell rung
     idle, waiters reçoivent         exécution successeur
```

Le doorbell comble le trou entre la dernière vérification d'éligibilité d'un drain et la transition idle : ces deux opérations ne peuvent pas être atomiques.

`active` renvoie les sessions réellement en cours ; `draining` exclut les fenêtres de settlement ; `awaitIdle` ne démarre jamais de travail.

## 4. Drain

`SessionRunnerLLM.drain(input)` est un **turn**. Il :

1. vérifie s'il y a du travail admissible (`SessionInbox.boundary`) ; sinon, termine ;
2. attend l'activation des plugins ;
3. répare les compactions et tool calls stale ;
4. boucle :
   - prend le prochain élément d'inbox ou step ;
   - exécute un step ;
   - traite les outils ;
   - décide de continuer, compacter, passer la main ou s'arrêter ;
5. publie le terminal d'exécution.

Points d'insertion (`Position`/`Reach`) : le runner peut insérer un prompt avant un step, après un step, à la frontière d'un turn, ou forcer un step supplémentaire. `promotable` distingue les entrées qui peuvent être promues en message visible.

### Résultats de drain

`DrainResult` :

- `Complete` : plus rien à faire ;
- `Reloaded` : la Location a été fermée/rechargée, il faut reprendre ;
- `Handoff` : passage de relais (Code Mode, sous-agent) ;
- `Continue` : un step supplémentaire est nécessaire.

## 5. Un step

`session/runner/step.ts` exécute **un appel modèle** :

1. capture un snapshot initial des fichiers (en parallèle) ;
2. prépare la requête (`SessionModelRequest`) et les options (tools, température, raisonnement) ;
3. publie `session.step.started` ;
4. ouvre le stream provider (`AI.Service.stream`) ;
5. publie les événements de streaming :
   - `text.started/delta/ended` ;
   - `reasoning.started/delta/ended` ;
   - `tool.input.started/delta/ended` ;
6. à la fin du stream, lance les outils en parallèle (ou séquentiellement selon le provider) ;
7. attend les outils, classifie leurs exits (succès, échec, interruption, refus) ;
8. capture un snapshot final et calcule les diffs ;
9. enregistre l'usage (`SessionUsage.record`) ;
10. publie `session.step.ended` ou `session.step.failed`.

### Outils pendant un step

- un outil peut être **durable** : il devient un job et le step peut se terminer avant sa fin ;
- un outil peut être **idempotent** : un replay ne le ré-exécute pas ;
- un outil peut demander une **permission** : le step attend la réponse ou est interrompu ;
- les outils `providerExecuted` sont exécutés par le provider et seulement enregistrés ;
- les résultats manquants sont marqués `tool.result-missing`.

### Annulation coopérative

`makeCancel()` fournit un déclencheur et une porte. À l'interruption :

- pour une interruption **utilisateur**, les outils qui coopèrent sont annulés ;
- les autres reçoivent un délai de grâce (`COOPERATIVE_STOP = "5 seconds"`) avant d'être interrompus ;
- un outil qui a déjà produit un effet ne doit pas être rejoué automatiquement.

## 6. Retry

`session/runner/retry.ts` :

- interroge `ModelRetry.policy` (délai, nombre de tentatives, raison) ;
- publie `session.retry.scheduled` ;
- attend le délai en tenant compte du temps déjà écoulé ;
- laisse les plugins observer/ajuster la décision ;
- ne réessaie que les erreurs déclarées retryables par `@opencode/ai` (`RateLimit`, `ProviderInternal`, `Transport`, etc.).

Le retry est **par step**, pas par tour : un échec de stream peut être retenté sans perdre les messages déjà produits, mais les deltas déjà publiés restent visibles.

## 7. Max steps

`MAX_STEPS_PROMPT` est un message système injecté quand la limite de steps d'un turn est atteinte :

> CRITICAL — MAXIMUM STEPS REACHED…

Il demande au modèle de conclure sans relancer de travail. La limite évite les boucles infinies d'outils et protège le budget.

## 8. Requête modèle

`SessionModelRequest` prépare :

- les messages (`to-llm-message.ts`) : système, historique, instructions, skills, résultats d'outils ;
- le modèle résolu (provider, id, variante, capacités, coût) ;
- les outils exposés (snapshot filtré par policy) ;
- les options de raisonnement, température, cache, max tokens ;
- les médias (limites, récupération jusqu'à `MAX_MEDIA_RECOVERIES = 4`).

`SessionModelTransport` gère le cycle de vie du client/provider pour la session et la fermeture propre (`close`) quand la Location est fermée.

## 9. Contexte et prompts

- `session/context.ts` assemble le contexte visible par le modèle.
- `session/history.ts` reconstruit l'historique en gérant compaction et revert.
- `session/system-prompt.ts` compose le prompt système (instructions, skills, outils, environnement, date, répertoire).
- `session/instructions.ts` et `instruction-state.ts` suivent les instructions découvertes et leur epoch.
- `session/cwd-instructions.ts` cherche les `AGENTS.md` du répertoire de travail.
- `runner/prompt/` contient les fragments de prompt (identité, outils, style, sécurité).

## 10. Streaming live

`runner/live-text.ts`, `live-tool-metadata.ts` et `publish-stream-event.ts` :

- bufferisent les deltas pour éviter une écriture par token ;
- publient des événements ordonnés ;
- maintiennent un état live pour l'UI (texte courant, outil courant) ;
- réconcilient l'état live avec la projection finale.

## 11. Handoff

Le **handoff** permet à un step de passer la main sans terminer le turn :

- Code Mode peut demander un handoff vers un sous-agent ou un nouvel agent ;
- `ServerHandoff` porte le signal ;
- le runner enregistre la position et reprend avec le nouveau contexte ;
- l'UI voit une transition, pas une fin de session.

## 12. Background

`SessionBackground` et `background-result.ts` :

- un outil ou un job peut continuer après la fin du step ;
- le résultat est injecté plus tard comme message synthétique ;
- `session.background` permet à l'UI de suivre ces travaux ;
- l'interruption d'une session interrompt ses jobs possédés, selon `stop-tree.ts`.

## 13. Compaction dans le runner

Le runner vérifie à chaque frontière :

- la fenêtre de contexte (`context-usage`) ;
- les seuils de compaction (`compaction.ts`) ;
- les barrières de compaction dans l'inbox.

Si nécessaire, il exécute la compaction avant le step suivant, puis reprend. Une compaction peut être automatique ou demandée par l'utilisateur.

## 14. Erreurs

`session/error.ts` et `to-session-error.ts` normalisent :

- erreurs provider (`AIError` → `SessionError`) ;
- erreurs d'outil ;
- erreurs de permission/refus ;
- interruptions ;
- erreurs de stockage.

Une erreur terminale publie `session.execution.failed` et libère le claim. Une erreur de step non terminale peut être retentée ou remontée comme message d'erreur.

## 15. Invariants

1. Un seul fiber d'exécution par session dans un processus.
2. Un claim durable par turn, libéré seulement par un terminal non-shutdown.
3. Un step = un stream provider.
4. Les outils sont lancés après la fin du stream, sauf exécution provider.
5. Un outil non idempotent n'est jamais rejoué automatiquement.
6. Le runner ne perd pas un prompt admis : il reste dans l'inbox jusqu'à livraison ou annulation.
7. Une Location fermée provoque un `Reloaded`, pas une perte de turn.
