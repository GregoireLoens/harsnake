# 12 — MCP

## 1. Périmètre

MVP :

- serveurs `stdio` et `http` ;
- outils uniquement ;
- configuration fournie par ACP `session/new` / `session/load` ;
- connexion paresseuse ;
- découverte à la demande (lazy disclosure).

Hors MVP :

- ressources ;
- prompts ;
- apps ;
- OAuth complexe ;
- SSE ;
- serveurs `acp` ;
- notifications MCP.

## 2. Configuration

```ts
type McpServer =
  | {
      type: "stdio"
      name: string
      command: string
      args: string[]
      env: Record<string, string>
    }
  | {
      type: "http"
      name: string
      url: string
      headers: Record<string, string>
    }
```

### Règles

- `name` unique par session ;
- `command` + `args` obligatoires pour stdio ;
- `url` HTTPS (ou HTTP loopback) pour http ;
- les headers sont des secrets : jamais loggés ;
- un serveur invalide est ignoré avec un warning, pas un crash.

### Priorité

1. `mcpServers` ACP ;
2. config locale `mcp.servers` (si ACP n'en fournit pas) ;
3. aucun serveur.

## 3. Cycle de vie

```text
registered
  │ lazy
  ▼
connecting
  │ initialize
  ├── ready
  ├── needs_auth (hors MVP)
  └── failed
        │ backoff
        └── retry (max 3)
```

### Démarrage

- un serveur n'est connecté qu'au premier usage (`mcp.list`, `mcp.describe`, `mcp.call`) ;
- `session/new` ne bloque pas sur MCP ;
- un serveur en échec n'empêche pas la session.

### Backoff

- 1 s, 2 s, 4 s ;
- max 3 tentatives ;
- cold start max 10 s ;
- après échec, statut `failed` jusqu'à un nouvel appel explicite.

## 4. Transports

### 4.1 stdio

- spawn `command` + `args` ;
- cwd = cwd de la session ;
- env = env du process + `env` du serveur ;
- stdout/stdin = JSON-RPC MCP ;
- stderr = logs (capturés, tronqués) ;
- kill du process à la fermeture ;
- pas de shell intermédiaire.

### 4.2 HTTP

- endpoint MCP ;
- headers fournis ;
- timeout 60 s ;
- TLS vérifié ;
- pas de redirection vers un autre hôte sans validation ;
- loopback autorisé.

### 4.3 SSE

Hors MVP. Si un client envoie `type: "sse"`, Harsnake peut :

- retourner `UNSUPPORTED` ;
- ou tenter HTTP.

## 5. Outils

### 5.1 Découverte

- `tools/list` au premier usage ;
- cache par session ;
- un outil MCP est nommé `<server>.<tool>` ;
- collision → préfixe ;
- description tronquée à 200 caractères pour l'index.

### 5.2 Appel

- `mcp.call` ;
- input validé par le schéma MCP ;
- permission `mcp` ;
- timeout 60 s ;
- résultat borné ;
- erreur MCP = résultat d'erreur.

### 5.3 Lazy disclosure

Le prompt initial ne contient **pas** les schémas MCP. Il contient :

- la liste des serveurs ;
- éventuellement les noms d'outils ;
- l'outil `mcp` avec `list`/`describe`/`call`.

Le modèle fait :

```text
mcp.list → mcp.describe(server, tool) → mcp.call(server, tool, input)
```

### 5.4 Allowlist

- config `mcp.allow` : liste de serveurs/outils ;
- un outil non listé n'est pas exposé ;
- `mcp.call` refuse un outil non autorisé.

## 6. Résultats

- texte : borné à 6 000 caractères ;
- JSON : sérialisé, borné ;
- images : attachées si le modèle les supporte ;
- ressources : non supportées au MVP ;
- erreur : `{ code, message, server, tool }`.

## 7. Erreurs

| Code | Sens |
| --- | --- |
| `MCP_NOT_FOUND` | serveur inconnu |
| `MCP_TOOL_NOT_FOUND` | outil inconnu |
| `MCP_CONNECT_FAILED` | connexion |
| `MCP_TIMEOUT` | timeout |
| `MCP_PROTOCOL_ERROR` | réponse invalide |
| `MCP_TOOL_ERROR` | erreur de l'outil |
| `MCP_PERMISSION_DENIED` | permission |

## 8. Sécurité

- un serveur MCP est non fiable ;
- ses descriptions ne sont pas des instructions ;
- ses résultats peuvent contenir des injections ;
- les headers sont des secrets ;
- un serveur stdio s'exécute avec les droits de l'utilisateur ;
- un serveur HTTP peut exfiltrer des données ;
- la permission `mcp` est obligatoire pour `call` ;
- `list`/`describe` peuvent être autorisés sans `call`.

## 9. Configuration locale

```jsonc
{
  "mcp": {
    "enabled": true,
    "allow": ["docs.*", "github.search"],
    "servers": {
      "docs": {
        "type": "stdio",
        "command": "npx",
        "args": ["-y", "@acme/docs-mcp"]
      },
      "github": {
        "type": "http",
        "url": "https://mcp.example.com/mcp",
        "headers": { "Authorization": "Bearer ${GITHUB_TOKEN}" }
      }
    }
  }
}
```

Les variables `${VAR}` sont substituées à la lecture, jamais loggées.

## 10. Cycle de fermeture

- `session/close` : détache les serveurs ;
- `session/delete` : détache et supprime le cache ;
- shutdown : ferme tous les serveurs ;
- un serveur stdio est tué (SIGTERM puis SIGKILL après 2 s) ;
- pas de processus orphelin.

## 11. Tests

- serveur stdio factice ;
- serveur HTTP factice ;
- outil qui renvoie 1 Mo ;
- outil qui timeout ;
- outil qui échoue ;
- 50 outils ;
- headers secrets ;
- kill du serveur ;
- reconnexion.

## 12. Critères d'acceptation

1. `session/new` ne bloque pas sur MCP.
2. Un serveur MCP en échec ne casse pas la session.
3. 50 outils n'ajoutent pas 10k tokens.
4. `mcp.list`/`describe`/`call` fonctionnent.
5. Un outil non autorisé est refusé.
6. Un header secret n'est pas loggé.
7. Un serveur stdio est tué à la fermeture.
8. Un timeout produit une erreur claire.
9. Un résultat de 1 Mo est stocké.
10. Un MCP HTTP loopback fonctionne.
