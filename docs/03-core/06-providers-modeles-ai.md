# Providers, modèles et couche AI

## 1. Trois paquets

| Paquet | Rôle | Dépend de |
| --- | --- | --- |
| `@opencode/schema` | contrats `Provider`, `Model`, `LLM`, `AI` | — |
| `@opencode/ai` | protocoles, streaming, outils, erreurs | schema |
| `@opencode/core` | résolution Provider/Model, credentials, policies | schema, ai |

`@opencode/ai` ne dépend pas du serveur : il peut être utilisé par un embedder ou un test. Il n'utilise **pas** le Vercel AI SDK ; le transport est `HttpClient` d'Effect, avec des adaptateurs par protocole.

## 2. Modèle de données

```ts
Model = {
  kind: "language" | "image" | "speech" | "transcription" | "video" | "decision" | "embedding"
  id, provider,
  auth, api, options,
  capabilities, compatibility, limits, cost, modalities
}
```

- `api` : protocole et endpoint (Chat Completions, Responses, Messages, Gemini, Converse…).
- `auth` : clé, OAuth, token, AWS, Google.
- `capabilities` : outils, raisonnement, cache, sortie structurée, température, top-p/k, `store`, `streamUsage`, `serviceTier`.
- `compatibility` : particularités d'encodage (`reasoningField`, `maxTokensField`, `requireReasoning`, `requireFinishReason`, `requireAssistantAfterTool`, `requireAssistantContent`, `zaiToolStream`, `requireSignature`).
- `limits` : contexte, sortie, médias.
- `cost` : entrée/sortie/cache par million de tokens.
- `modalities` : entrée/sortie (texte, image, audio, vidéo, PDF).

Les modèles non-texte utilisent `Deployment<K>` (`api`, `options`).

## 3. Résolution côté Core

`packages/core/src/provider.ts` expose `Provider.Service` :

- charge les définitions depuis la config, `models.dev`, les plugins et les intégrations ;
- résout les credentials (clé explicite, OAuth, variables d'environnement) ;
- expose `list`, `get`, `definitions`, `models` ;
- publie `provider.updated` quand le catalogue change ;
- applique les policies `provider.use` et `integration.use`.

`packages/core/src/model.ts` expose `Model.Service` :

- `list(providerID?)`, `resolve(ref)`, `select`, `default` ;
- filtre les modèles non-chat du catalogue principal ;
- gère les variantes (`provider/model#variant`) et les vitesses expérimentales ;
- `defaultModel` est un état éditable ;
- `model-resolver.ts` choisit provider/modèle selon la session, l'agent, la config et les disponibilités ;
- `model-retry.ts` décide des retries.

`Model.Ref` s'écrit `provider/model` ou `provider/model#variant` et se parse via `Model.Ref.parse`.

## 4. Catalogue models.dev

`packages/core/src/models-dev/` :

- télécharge et met en cache le catalogue public ;
- le projet peut le remplacer (`ModelsDev.configured`) ;
- Workerd ne fetch pas par défaut ;
- les entrées inconnues sont ignorées ;
- le catalogue fournit coûts, limites, capacités et compatibilité par défaut ;
- les overrides de config priment.

## 5. Authentification

Ordre de résolution d'un provider :

1. credential OAuth/console (table `credential`) ;
2. clé explicite dans la config (`providers.<id>.options.apiKey`) ;
3. `authToken` / headers ;
4. variables d'environnement du provider (`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, etc.) ;
5. identité (`{identity:<id>}`) si le flag est actif.

Les credentials sont rafraîchis par `Credential.Service` avec un flock pour éviter les refresh concurrents. Un provider peut être correctement configuré et refusé par une policy : ce sont deux couches distinctes.

## 6. Architecture de `@opencode/ai`

### Entrées

- `src/index.ts` : client promise-first (`AI.make`, `ai`) ;
- `src/effect.ts` : variante Effect ;
- `src/ai.ts` : `AIService`, layers, middlewares, TLS ;
- `src/api.ts` : `KindMap` et familles d'API.

### Exécution

- `src/route/executor.ts` : envoi HTTP, classification des échecs, middlewares, timeouts ;
- `src/route/client.ts` : compilation d'une requête (`LLMRequest`) ;
- `src/route/protocol.ts` : contrat `Protocol` (`body.from`, `stream.event`, `initial`, `step`, `terminal`, `onHalt`) ;
- `src/route/media-protocol.ts` : protocoles média (`Inline`, `Queued`, `Streamed`) ;
- `src/route/transport/` : HTTP, WebSocket, pool et channel.

### Messages

`src/schema/messages.ts` :

- rôles `system`, `user`, `assistant`, `tool` ;
- parties `text`, `media`, `tool-call`, `tool-result`, `reasoning`, `compaction`, `encrypted-compaction`, `effort` ;
- `Message` est une union typée.

### Streaming

Tags de `StreamEvent` :

```text
step-start, step-finish, finish, text-start/delta/end,
reasoning-start/delta/end, tool-input-start/delta/end/error,
tool-call, tool-result, media, raw
```

`Usage` est une classe avec des totaux inclusifs et un invariant de ventilation non chevauchante (entrée, sortie, raisonnement, cache read/write).

## 7. Protocoles et providers

`src/providers/index.ts` exporte 39 fabriques :

`alibaba`, `anthropic`, `anthropicCompatible`, `amazonBedrock`, `assemblyai`, `azure`, `baseten`, `byteplus`, `cartesia`, `cerebras`, `cohere`, `cloudflareAIGateway`, `cloudflareWorkersAI`, `deepinfra`, `deepgram`, `deepseek`, `digitalocean`, `elevenlabs`, `fireworks`, `google`, `googleVertex`, `groq`, `meta`, `minimax`, `mistral`, `moonshot`, `openai`, `openaiCompatible`, `openaiCompatibleResponses`, `opencode`, `openrouter`, `togetherai`, `typesafeAI`, `vercelAIGateway`, `venice`, `volcengine`, `xai`, `zai`, `zaiCodingPlan`.

`src/apis.ts` expose les API réutilisables : `ChatCompletions`, `Responses`, `Messages`, `Gemini`, `Interactions`, `Converse`, `CohereChat`, `MistralChat`, `OpenAIImages`, `OpenAIEmbeddings`, `SystemOne`.

`Provider.entrypoint` sert aux paquets fournisseurs qui exportent un chemin `provider/model` et imposent une API nommée.

## 8. Outils et function calling

`src/tool.ts` :

- `Tool` (nom, description, input/output, execute, `toModelOutput`, `freeform`) ;
- `ExecutableTool`, `ToolFailure`, `build` ;
- `ToolRuntime.dispatch` ;
- `loop.ts` : `pendingCalls`, `stepAssistant`, `stepMessages`, `nextRequest`, `addUsage`, `collect` ;
- `tool-history.ts`, `tool-updates.ts`.

Le contrat public `src/schema/tools.ts` définit `ToolDefinition`, `ToolNamespace`, `ToolEntry`, `ToolResultValue`, `Freeform`. Les namespaces regroupent des outils sans changer le nom vu par le modèle.

## 9. Erreurs et retries

`AIErrorReason` (13 tags) :

`InvalidRequest`, `UnsupportedOperation`, `Authentication`, `RateLimit`, `QuotaExceeded`, `ContentPolicy`, `ProviderInternal`, `Transport`, `InvalidProviderOutput`, `UnknownProvider`, `Timeout`, `AnswerCutOff`, `JobIncomplete`.

`AIError` expose `status`, `code`, `retryAfterMs`, `retryHint`, `details`, `isContextOverflow`, `isRetryable`.

`isRetryable` est vrai pour :

- `RateLimit` ;
- `ProviderInternal` ;
- `Transport` (sauf livraison rejetée ou écriture acceptée) ;
- `InvalidProviderOutput` limité à `incomplete-stream` ;
- `UnknownProvider`.

Le header `x-should-retry: true|false` prime.

Le seul backoff interne est dans `src/route/media.ts` : lectures de statut/résultat, 8 tentatives max, exponentiel jitté à partir de 1 s, plafonné à 30 s, respect de `retryAfterMs`. Le chemin texte ne réessaie pas de lui-même : le runner décide.

## 10. Médias

- `src/image.ts`, `speech.ts`, `transcription.ts`, `video.ts`, `decision.ts`, `embedding.ts` : modèles et requêtes spécialisés ;
- `src/media.ts` : `Asset`, `Source` (`bytes`, `base64`, `url`, `ref`), `Kind` ;
- `src/generation.ts` : `Job`, `Poll`, `ProgressEvent`, `polling`, `wait`, `resultEvents` ;
- protocoles média : `Inline` (une requête/réponse), `Queued` (submit → status → result → cancel), `Streamed` (frames, `step`, `finish`).

Les adaptateurs incluent `openai-images`, `google-images`, `elevenlabs-speech`, `deepgram-transcription`, `xai-video`, `seedance-video`.

## 11. Compatibilité des messages

`src/protocols/shared.ts` centralise :

- normalisation des champs optionnels (`optionalNull`, `optionalNullish`, `lenient`) ;
- frames sans `type` ;
- coûts rapportés (`ReportedBilling`, Copilot) ;
- `Usage` (`totalTokens`, `subtractTokens`, `tokenFlow`, `modalityUsage`) ;
- clés de cache (`promptCacheKey`) ;
- accumulation d'appels d'outils (`ToolAccumulator`) ;
- `flattenRequest`.

Chaque protocole convertit `LLMRequest` vers son corps natif et reverse les événements natifs vers `StreamEvent`.

## 12. Coûts et usage

- `Money.USD` et `USDPerMillionTokens` dans Schema.
- `SessionUsage.record(usage, cost)` calcule le coût d'un step.
- Les coûts rapportés par le provider peuvent remplacer l'estimation.
- Les totaux de session sont projetés dans `session_v2` (`cost`, `tokens_*`).
- `usage-limits.ts` et `Usage` exposent les limites de plan.

## 13. Sélection d'un modèle

Ordre approximatif :

1. modèle de session (`session.model.selected`) ;
2. modèle de l'agent ;
3. modèle par défaut de la config (`model`) ;
4. modèle par défaut du provider ;
5. premier modèle disponible compatible avec les capacités demandées.

Si le modèle demandé est inconnu → `ModelNotFoundError` ; s'il ne supporte pas l'opération → `UnsupportedModelError` (422) ou fallback explicite.

## 14. Invariants

1. Un modèle est toujours résolu avec un provider et une API.
2. Les capabilities sont vérifiées avant d'envoyer outils/raisonnement/cache.
3. Un stream a un seul terminal (`finish` ou erreur).
4. Les retries ne dupliquent jamais un effet d'outil.
5. Un credential n'est jamais loggé ni renvoyé au client.
6. Une policy `provider.use: deny` est appliquée avant tout appel réseau.

## 15. Fichiers de référence

- `packages/ai/src/` : `api.ts`, `model.ts`, `provider.ts`, `route/`, `protocols/`, `providers/`, `schema/`, `tool.ts`, `loop.ts`, `media.ts`, `generation.ts`.
- `packages/core/src/provider.ts`, `model.ts`, `model-resolver.ts`, `model-retry.ts`, `models-dev/`, `credential.ts`, `integration.ts`, `identity.ts`.
- `packages/schema/src/provider.ts`, `model.ts`, `model-compatibility.ts`, `llm.ts`, `money.ts`, `token-usage.ts`, `usage-limits.ts`.
- `specs/v2/provider-policy.md`, `specs/v2/claude-agent-provider.md`.
