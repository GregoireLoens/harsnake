# 05 — Boucle agent

## 1. Unités

| Unité | Définition |
| --- | --- |
| **Turn** | un prompt admis jusqu'à l'inactivité. |
| **Step** | un appel modèle. |
| **Tool call** | un appel d'outil demandé par le modèle. |
| **Drain** | l'exécution d'un turn par le runner. |
| **Finish** | la raison de fin d'un step/turn. |

Un turn peut contenir plusieurs steps (outils, retries, compaction).

## 2. Boucle

```text
drain(session)
  │
  ├─ réparer l'état stale
  ├─ prendre le prochain item d'inbox
  ├─ si compaction due → compacter
  ├─ construire la requête
  ├─ appeler le modèle (stream)
  ├─ publier les deltas
  ├─ exécuter les outils
  ├─ enregistrer l'usage
  ├─ décider : continuer | terminer | handoff | compaction
  └─ répéter
```

## 3. Préparation d'un step

### 3.1 Contexte

Le contexte est assemblé dans cet ordre :

1. prompt système (stable) ;
2. définitions d'outils (stables) ;
3. instructions/skills (stables ou à la demande) ;
4. résumé de compaction (si présent) ;
5. messages récents ;
6. message courant.

L'ordre est important pour le **prefix caching**.

### 3.2 Messages

- Les messages `user` et `assistant` sont envoyés.
- Les messages `synthetic` sont envoyés comme `user` avec un préfixe explicite.
- Les messages `shell` sont convertis en résultat d'outil ou en message utilisateur selon le contexte.
- Les messages `compaction` ne sont pas envoyés (le résumé l'est).
- Les messages `idle` ne sont pas envoyés.
- Les raisonnements ne sont renvoyés que si le modèle les accepte (même provider/modèle).
- Les tool calls et résultats sont envoyés dans l'ordre.

### 3.3 Outils

- Seuls les outils autorisés par l'agent et la policy sont envoyés.
- Les outils sont triés de façon stable.
- Les schémas sont minimaux.
- Un outil désactivé ne doit pas apparaître.

### 3.4 Budget

Avant l'appel :

- estimer les tokens du prompt ;
- si au-dessus du budget :
  - réduire les sorties d'outils ;
  - retirer les messages anciens ;
  - compacter si nécessaire ;
  - si toujours trop grand → erreur `ContextOverflow`.

## 4. Appel modèle

### 4.1 Requête

```ts
{
  model: Model.Ref,
  messages: Message[],
  tools: ToolDefinition[],
  temperature?: number,
  topP?: number,
  maxTokens?: number,
  reasoning?: { effort?: string; budget?: number },
  cache?: { key?: string },
  stream: true
}
```

### 4.2 Réponse

- stream de deltas ;
- tool calls ;
- usage ;
- finish reason.

### 4.3 Timeouts

- connexion : 10 s ;
- premier token : 120 s (local peut être lent) ;
- inactivité du stream : 120 s ;
- durée totale d'un step : configurable (défaut 30 min) ;
- un timeout est une erreur `Timeout` retryable ou non selon le provider.

## 5. Streaming

### 5.1 Deltas

- texte → `agent_message_chunk` ;
- raisonnement → `agent_thought_chunk` ;
- outil → `tool_call` / `tool_call_update`.

### 5.2 Buffering

- Les deltas sont envoyés au client au fil de l'eau.
- Un buffer de 20–50 ms peut regrouper les petits deltas.
- Le texte final n'est pas renvoyé en entier.
- Les événements durables (`text.started/ended`) servent à la projection, pas au stream.

### 5.3 Ordre

- texte et raisonnement peuvent être entrelacés ;
- un tool call est annoncé avant ses mises à jour ;
- un résultat d'outil est publié après la fin du tool call.

## 6. Outils

### 6.1 Détection

- Le provider renvoie un ou plusieurs tool calls.
- Les arguments sont accumulés (`tool-input.delta`) puis validés.
- Un input invalide devient un résultat d'erreur, pas un crash.

### 6.2 Exécution

- Les outils indépendants peuvent être exécutés en parallèle.
- Un outil qui écrit ne doit pas s'exécuter en parallèle d'un autre outil qui écrit dans le même fichier (verrou par chemin).
- Les permissions sont évaluées avant l'exécution.
- Un outil peut être durable (job) ; le step peut se terminer avant sa fin.

### 6.3 Résultats

- résultat borné ;
- erreur lisible ;
- `tool_call_update` terminal ;
- usage éventuel.

## 7. Décision de continuation

Après un step :

| Condition | Action |
| --- | --- |
| tool calls exécutés | nouveau step avec les résultats |
| `finish: stop` | terminer le turn |
| `finish: length` | demander une continuation ou terminer |
| `finish: tool_calls` | exécuter les outils |
| `finish: content_filter` | terminer avec erreur |
| compaction due | compacter puis continuer |
| max steps atteint | terminer avec `max_turn_requests` |
| main limité | handoff ou terminer |
| permission refusée | erreur d'outil, continuer |
| annulation | terminer `cancelled` |

## 8. Retries

### 8.1 Retryables

- `RateLimit`
- `ProviderInternal`
- `Transport` (sauf effet déjà accepté)
- `InvalidProviderOutput` (stream incomplet)
- `UnknownProvider` (si un fallback existe)

### 8.2 Non retryables

- `Authentication`
- `InvalidRequest`
- `ContentPolicy`
- `UnsupportedOperation`
- `QuotaExceeded` (sauf reset)
- `AnswerCutOff` (si le modèle a produit une réponse partielle acceptable)

### 8.3 Politique

- max 3 tentatives ;
- backoff exponentiel jitté : 1 s, 2 s, 4 s ;
- respect de `retry-after` ;
- un retry ne rejoue pas un outil déjà exécuté ;
- un retry de stream reprend au dernier état stable.

## 9. Compaction

### 9.1 Déclenchement

- avant un step si l'occupation dépasse le seuil ;
- sur demande (`session/compact` interne ou commande) ;
- jamais au milieu d'un stream.

### 9.2 Algorithme

1. sélectionner les messages à résumer ;
2. conserver les N derniers messages (budget `keep`) ;
3. réduire la transcription par niveaux ;
4. appeler le modèle de compaction ;
5. valider le template ;
6. réécrire l'historique ;
7. publier `compaction.started/ended`.

### 9.3 Échec

- l'historique d'origine est conservé ;
- le turn peut continuer si le contexte le permet ;
- sinon erreur `ContextOverflow`.

## 10. Sous-agents

### 10.1 Création

- outil `task` ;
- agent `explore` ou `general` ;
- session enfant `parentID` ;
- job `subagent` ;
- budget tokens et max steps.

### 10.2 Résultat

- un résumé structuré est injecté dans le parent ;
- les détails restent dans la session enfant ;
- le parent peut charger la session enfant si besoin.

### 10.3 Annulation

- annuler le parent annule les enfants ;
- un enfant ne peut pas poser de question ;
- profondeur max 2.

## 11. Handoff

Un handoff permet de passer à un autre agent/modèle sans terminer le turn :

- utilisé par Code Mode ou un sous-agent ;
- conserve la position dans le turn ;
- le nouveau contexte reçoit un résumé ;
- le client voit une transition, pas une fin.

MVP : handoff désactivé.

## 12. Annulation

### 12.1 Utilisateur

- `session/cancel` ;
- `Session.interrupt` ;
- outils coopératifs annulés ;
- autres outils : 5 s de grâce ;
- `stopReason: "cancelled"`.

### 12.2 Shutdown

- claim conservé ;
- session reprise au prochain démarrage.

### 12.3 Timeout

- step interrompu ;
- `stopReason: "max_tokens"` ou erreur `Timeout`.

## 13. Max steps

- défaut : 50 steps par turn ;
- configurable par agent ;
- à la limite, un message système demande de conclure ;
- si le modèle continue, le turn termine avec `max_turn_requests`.

## 14. Erreurs

| Erreur | Effet |
| --- | --- |
| provider | retry ou turn failed |
| outil | résultat d'erreur |
| permission | refus, continuer |
| compaction | historique conservé |
| contexte | compaction ou échec |
| annulation | turn cancelled |
| bug | turn failed, log |

## 15. Budgets

- `maxSteps` ;
- `maxTokensPerTurn` ;
- `maxToolOutputTokens` ;
- `maxContextTokens` ;
- `maxSubagentTokens` ;
- `maxWallClockMs`.

Un budget dépassé produit une erreur explicite, pas une boucle infinie.

## 16. Critères d'acceptation

1. Un turn simple = un step.
2. Un turn avec outil = deux steps.
3. Un retry ne duplique pas l'outil.
4. Une compaction ne s'exécute pas pendant un stream.
5. Un `cancel` termine en < 5 s.
6. Un `maxSteps` termine proprement.
7. Un sous-agent ne bloque pas le parent.
8. Un handoff (phase 2) ne perd pas le turn.
9. Le ledger est émis à chaque step.
10. Aucun turn ne dépasse le budget configuré.
