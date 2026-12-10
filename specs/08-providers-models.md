# 08 — Providers et modèles

## 1. Principe

Un provider est un **endpoint compatible OpenAI** qui expose :

- `GET /models` (optionnel) ;
- `POST /chat/completions` (ou `/responses`) ;
- streaming SSE ;
- tool calls ;
- usage.

Un **profil de modèle** décrit les particularités que l'endpoint ne déclare pas : fenêtre, tokenizer, format d'outils, raisonnement, cache, limites.

## 2. Provider

```ts
interface Provider {
  id: string
  name: string
  baseURL: string
  apiKey?: string
  headers?: Record<string,string>
  models: ModelProfile[]
  timeoutMs?: number
  retry?: RetryPolicy
}
```

### 2.1 OpenAI-compatible

```ts
{
  id: "local-vllm",
  baseURL: "http://127.0.0.1:8000/v1",
  apiKey: "none",
  models: [
    { id: "Qwen/Qwen2.5-Coder-32B-Instruct", context: 32768, output: 8192, tokenizer: "qwen" }
  ]
}
```

Fonctionne avec :

- vLLM ;
- Ollama (`/v1`) ;
- llama.cpp server (`/v1`) ;
- LM Studio ;
- DeepSeek ;
- Qwen (DashScope compatible) ;
- GLM (Zhipu compatible) ;
- Kimi/Moonshot ;
- OpenRouter ;
- Together ;
- Fireworks ;
- Groq ;
- Cerebras ;
- un proxy maison.

### 2.2 Adaptateurs spécifiques

Un adaptateur n'est ajouté que si l'endpoint ne peut pas parler OpenAI-compatible. Exemples :

- Anthropic Messages ;
- Google Gemini ;
- AWS Bedrock Converse.

MVP : OpenAI-compatible uniquement.

## 3. Modèle

```ts
interface ModelProfile {
  id: string
  providerID: string
  context: number
  output: number
  tokenizer: "qwen" | "llama" | "deepseek" | "glm" | "openai" | "approx"
  toolFormat: "openai" | "json" | "xml"
  reasoning: "none" | "field" | "inline" | "separate"
  cache: "none" | "prefix" | "provider"
  supportsTools: boolean
  supportsImages: boolean
  supportsParallelTools: boolean
  temperature?: number
  topP?: number
  maxOutput?: number
  compatibility?: {
    maxTokensField?: "max_tokens" | "max_completion_tokens"
    reasoningField?: string
    requireFinishReason?: boolean
    requireAssistantAfterTool?: boolean
    requireAssistantContent?: boolean
    streamUsage?: boolean
  }
}
```

### 3.1 Profils intégrés

| Profil | Contexte | Tool format | Reasoning |
| --- | --- | --- | --- |
| `qwen-coder` | 32k/128k | OpenAI | separate |
| `deepseek` | 64k/128k | OpenAI | separate |
| `glm` | 128k | OpenAI | field |
| `llama` | 8k/32k/128k | OpenAI | none |
| `mistral` | 32k | OpenAI | none |
| `openai-compatible` | configurable | OpenAI | configurable |

### 3.2 Sélection

1. `session.model` ;
2. agent `model` ;
3. config `model` ;
4. premier modèle du profil par défaut.

Un modèle inconnu → `MODEL_NOT_FOUND`.

## 4. Requête

```ts
POST {baseURL}/chat/completions
{
  model: string,
  messages: [...],
  tools?: [...],
  tool_choice?: "auto",
  temperature?: number,
  top_p?: number,
  max_tokens?: number,
  stream: true,
  stream_options?: { include_usage: true },
  ...
}
```

### 4.1 Messages

- `system` : prompt système ;
- `user` : utilisateur/synthetic ;
- `assistant` : texte, tool calls, reasoning si supporté ;
- `tool` : résultat d'outil.

### 4.2 Tool calls

- format OpenAI `tools: [{ type: "function", function: { name, description, parameters } }]` ;
- `tool_choice: "auto"` ;
- arguments JSON string ;
- un modèle qui ne supporte pas les tools → `supportsTools: false`, outils non envoyés.

### 4.3 Reasoning

| Mode | Comportement |
| --- | --- |
| `none` | pas de reasoning |
| `field` | `reasoning_content` ou `reasoning` dans la réponse |
| `separate` | champ séparé, non renvoyé au modèle suivant |
| `inline` | ` thinking...</think>` dans le texte, filtré |

Le reasoning n'est **jamais** renvoyé au modèle suivant s'il n'est pas supporté.

## 5. Streaming

### 5.1 SSE

```text
data: {"choices":[{"delta":{"content":"Hello"}}]}
data: {"choices":[{"delta":{"tool_calls":[...]}}]}
data: [DONE]
```

### 5.2 Événements normalisés

```ts
type StreamEvent =
  | { type: "text.delta"; text: string }
  | { type: "reasoning.delta"; text: string }
  | { type: "tool.input.delta"; callID: string; delta: string }
  | { type: "tool.call"; callID: string; name: string; input: unknown }
  | { type: "usage"; usage: Usage }
  | { type: "finish"; reason: FinishReason }
```

### 5.3 Robustesse

- frames partielles ;
- `[DONE]` manquant ;
- JSON invalide ;
- tool call fragmenté ;
- stream interrompu ;
- keepalive comments.

## 6. Usage et coût

- `prompt_tokens`, `completion_tokens`, `total_tokens` ;
- `prompt_tokens_details.cached_tokens` si disponible ;
- coût calculé par modèle (`input`, `output`, `cache`) ;
- si le provider ne renvoie pas l'usage, estimer avec le tokenizer ;
- le ledger estime toujours, le provider fait foi quand il répond.

## 7. Erreurs

| Type | Cause | Retry |
| --- | --- | --- |
| `AUTH` | 401/403 | non |
| `RATE_LIMIT` | 429 | oui, `retry-after` |
| `QUOTA` | 402/429 quota | non |
| `CONTEXT_OVERFLOW` | 400 contexte | non (compacter) |
| `INVALID_REQUEST` | 400 | non |
| `CONTENT_POLICY` | 400/403 | non |
| `PROVIDER_INTERNAL` | 5xx | oui |
| `TRANSPORT` | réseau | oui |
| `TIMEOUT` | timeout | oui |
| `INVALID_OUTPUT` | stream/JSON | oui (limité) |
| `CANCELLED` | annulation | non |

### 7.1 Classification

- status HTTP ;
- code provider ;
- message ;
- `retry-after` ;
- `x-should-retry`.

### 7.2 Retry

- max 3 ;
- backoff 1/2/4 s jitté ;
- pas de retry si un outil a déjà été exécuté ;
- pas de retry sur `AUTH`, `INVALID_REQUEST`, `CONTENT_POLICY`, `QUOTA`.

## 8. Cache

### 8.1 Prefix caching

- ordre stable : système → outils → instructions → historique ;
- pas de timestamp dans le préfixe ;
- `cwd` et date à la fin ;
- ne pas réordonner les outils ;
- ne pas changer le prompt système entre deux steps.

### 8.2 Providers

- OpenAI : `prompt_cache_key` si supporté ;
- Anthropic : `cache_control` ;
- vLLM : prefix caching automatique ;
- llama.cpp : cache de préfixe ;
- si le provider ne supporte pas, pas de coût.

### 8.3 Mesure

- `cached_tokens` dans le ledger ;
- cache hit ratio par session ;
- alerte si < 30 % sur un provider qui le supporte.

## 9. Tokenizer

### 9.1 But

Estimer les tokens **avant** l'appel pour budgéter.

### 9.2 Implémentations

- `qwen` : tokenizer Qwen ;
- `llama` : tokenizer Llama ;
- `deepseek` : tokenizer DeepSeek ;
- `glm` : tokenizer GLM ;
- `openai` : tiktoken ;
- `approx` : `chars / 3.5` (fallback).

### 9.3 Règles

- le tokenizer est chargé à la demande ;
- pas de dépendance lourde au boot ;
- un tokenizer absent → `approx` avec marge 15 % ;
- le ledger indique `estimated: true/false`.

## 10. Modèles locaux

### 10.1 vLLM

- endpoint `/v1` ;
- tool calls via `--enable-auto-tool-choice --tool-call-parser` ;
- reasoning via `--reasoning-parser` ;
- prefix caching activé par défaut ;
- contexte configuré au lancement.

### 10.2 Ollama

- endpoint `/v1` ;
- tool calls selon le modèle ;
- pas de prefix caching garanti ;
- modèles quantifiés : qualité variable.

### 10.3 llama.cpp

- `llama-server --jinja` ;
- tool calls via template ;
- cache de préfixe ;
- contexte limité.

### 10.4 LM Studio

- endpoint `/v1` ;
- tool calls selon le modèle ;
- pas de contrôle fin.

### 10.5 Bonnes pratiques

- un modèle = un profil ;
- tester le tool calling avant de l'utiliser ;
- ne pas envoyer 30 outils à un 7B ;
- limiter la sortie ;
- utiliser un tokenizer réel ;
- surveiller les tokens de raisonnement.

## 11. Providers cloud open source

| Provider | Base URL | Notes |
| --- | --- | --- |
| DeepSeek | `https://api.deepseek.com/v1` | reasoning séparé |
| DashScope/Qwen | `https://dashscope.aliyuncs.com/compatible-mode/v1` | tools |
| Zhipu/GLM | `https://open.bigmodel.cn/api/paas/v4` | tools |
| Moonshot/Kimi | `https://api.moonshot.cn/v1` | tools |
| OpenRouter | `https://openrouter.ai/api/v1` | nombreux modèles |
| Together | `https://api.together.xyz/v1` | open source |
| Fireworks | `https://api.fireworks.ai/inference/v1` | open source |
| Groq | `https://api.groq.com/openai/v1` | rapide |
| Cerebras | `https://api.cerebras.ai/v1` | rapide |

Un seul adaptateur suffit ; les différences vont dans le profil.

## 12. Configuration

```jsonc
{
  "providers": {
    "local": {
      "type": "openai-compatible",
      "baseURL": "http://127.0.0.1:8000/v1",
      "apiKey": "none",
      "models": {
        "qwen-coder": {
          "id": "Qwen/Qwen2.5-Coder-32B-Instruct",
          "context": 32768,
          "output": 8192,
          "tokenizer": "qwen",
          "toolFormat": "openai",
          "reasoning": "separate",
          "supportsTools": true
        }
      }
    }
  },
  "model": "local/qwen-coder"
}
```

## 13. Critères d'acceptation

1. Un endpoint OpenAI-compatible fonctionne sans code spécifique.
2. Un tool call fragmenté est reconstruit.
3. Un stream coupé est retryé ou marqué failed.
4. Un modèle sans tools ne reçoit pas de tools.
5. Le tokenizer estime à ±15 %.
6. Le cache hit est mesuré.
7. Un 429 respecte `retry-after`.
8. Un contexte trop grand déclenche une compaction, pas une boucle.
9. Un reasoning non supporté n'est pas renvoyé.
10. Un modèle local 32k tient dans le budget.
