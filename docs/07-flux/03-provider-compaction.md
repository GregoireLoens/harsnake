# Flux : provider, streaming et compaction

## 1. Résolution du modèle

```text
session.model.selected
  │ sinon
agent.model
  │ sinon
config.model
  │ sinon
provider default
  │
  ▼
Model.Ref { providerID, id, variant? }
  │
  ▼
Provider.Service → credentials → policy
  │
  ▼
Model { api, auth, capabilities, limits, cost }
```

Si le provider est refusé par policy, l'appel échoue avant tout réseau.

## 2. Préparation de la requête

`SessionModelRequest` :

- historique (`SessionHistory`) ;
- messages système et instructions ;
- skills activées ;
- outils (`Tool.snapshot`) ;
- options : température, top-p, raisonnement, cache, max tokens ;
- médias (limites, récupération) ;
- variante de modèle.

La requête est convertie en `LLMRequest` par `@opencode/ai`.

## 3. Transport

- `route/client.ts` compile l'endpoint et le protocole ;
- `route/executor.ts` envoie via `HttpClient` ;
- transport HTTP, WebSocket ou pool ;
- frames SSE JSON, event stream AWS ou messages WS ;
- décodage par le schéma du protocole.

## 4. Streaming

Événements normalisés :

```text
step-start
text-start/delta/end
reasoning-start/delta/end
tool-input-start/delta/end/error
tool-call
tool-result
step-finish
finish
media
raw
```

Le runner publie les événements de session correspondants et projette les parties.

## 5. Usage et coût

- `Usage` : entrée, sortie, raisonnement, cache read/write ;
- `SessionUsage.record(usage, cost)` ;
- coûts rapportés par le provider prioritaires ;
- agrégats dans `session_v2` ;
- `usage-limits` pour les plans.

## 6. Erreurs

`AIErrorReason` :

- `Authentication`, `RateLimit`, `QuotaExceeded`, `ContentPolicy` ;
- `ProviderInternal`, `Transport`, `Timeout` ;
- `InvalidRequest`, `UnsupportedOperation` ;
- `InvalidProviderOutput`, `UnknownProvider`, `AnswerCutOff`, `JobIncomplete`.

`isRetryable` décide ; `x-should-retry` prime. Le runner planifie un retry (`session.retry.scheduled`) ou termine.

## 7. Contexte

`context-usage` estime :

- tokens de texte ;
- images/PDF ;
- sorties d'outils ;
- instructions/skills.

Si l'occupation dépasse `fenêtre - buffer - réserve`, une compaction est déclenchée.

## 8. Compaction

```text
seuil atteint
  │
  ├─ background: résumé précalculé (si activé)
  │
  ▼
barrière de compaction dans l'inbox
  │
  ▼
summarizer (modèle)
  │ transcript réduit par niveaux
  ▼
checkpoint structuré
  │
  ▼
historique réécrit, queue conservée
  │
  ▼
session.compaction.ended
```

Le résumé préserve :

- objectif ;
- décisions ;
- état du travail ;
- prochaine action ;
- fichiers ;
- contexte important.

Il ne résume pas les instructions ni l'environnement.

## 9. Reprise après compaction

- le step suivant repart du checkpoint ;
- les messages récents restent verbatim ;
- les outils en cours ne sont pas rejoués ;
- l'usage de la compaction est facturé.

## 10. Défaillances

| Étape | Échec | Conséquence |
| --- | --- | --- |
| résolution | provider inconnu | erreur, pas d'appel |
| policy | deny | erreur |
| transport | réseau | retry ou erreur |
| stream | coupure | retry ou step failed |
| compaction | summarizer | historique conservé |
| média | trop gros | réduction ou erreur |

## 11. Invariants

1. Une policy est appliquée avant le réseau.
2. Un stream a un seul terminal.
3. Un retry ne duplique pas un effet d'outil.
4. Une compaction ne s'exécute pas au milieu d'un stream.
5. Un échec de compaction ne détruit pas l'historique.
6. Le coût est imputé à la session.

## 12. Fichiers de référence

- `packages/ai/src/route/*`, `protocols/*`, `providers/*`, `schema/events.ts`, `schema/errors.ts`.
- `packages/core/src/session/model-request.ts`, `model-transport.ts`, `runner/step.ts`, `runner/retry.ts`.
- `packages/core/src/session/compaction.ts`, `context-usage.ts`.
- `packages/core/src/provider.ts`, `model.ts`, `model-resolver.ts`, `model-retry.ts`.
- `packages/schema/src/provider.ts`, `model.ts`, `model-compatibility.ts`.
