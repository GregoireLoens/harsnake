# Plugins externes officiels

## 1. Statut

`packages/plugins/*` sont des plugins **installables séparément depuis Git**. Ils ne sont :

- ni bundlés avec OpenCode ;
- ni ajoutés aux dépendances de Core ;
- ni dans le registre des built-ins ;
- ni dans `.opencode/plugins/` par défaut.

Chaque paquet expose `index.ts` directement, sans build, avec les exports `.` et `./server`.

| Plugin | Provider | Capabilities |
| --- | --- | --- |
| Cloudflare artifacts | `cloudflare` | static, spa, server-code, sqlite, kv, blob, cron |
| S3 artifacts | `s3` | static, spa |
| Vercel artifacts | `vercel` | static, spa, server-code, blob, cron |
| Figma | — | MCP distant + skills |

Tous les artefacts publiés sont **publics** par défaut.

## 2. Cloudflare artifacts

`packages/plugins/cloudflare-artifacts/index.ts` :

- activé si `accountId` + `apiToken` (options ou `CLOUDFLARE_ACCOUNT_ID`/`CLOUDFLARE_API_TOKEN`) et `experimental.artifacts` ;
- un Worker par artefact ;
- sert les assets ;
- bundle le serveur ;
- provisionne D1/KV/R2 ;
- applique les migrations dans `d1_migrations` ;
- configure les Cron Triggers.

Supprimer l'artefact supprime le Worker mais **conserve** bases, namespaces et buckets.

## 3. S3 artifacts

`packages/plugins/s3-artifacts/index.ts` :

- exige `bucket` et `publicBaseUrl` ;
- accepte `prefix`, `region`, `endpoint`, `spaRewrite` ;
- clés explicites ou `AWS_ACCESS_KEY_ID`/`AWS_SECRET_ACCESS_KEY`/profil `~/.aws/credentials` ;
- requêtes SigV4, style path ;
- un entry Markdown est rendu en HTML avec `marked` ;
- le receipt conserve préfixe et clés pour mise à jour/suppression.

## 4. Vercel artifacts

`packages/plugins/vercel-artifacts/index.ts` :

- token `VERCEL_TOKEN` ou option `token` ;
- `teamId`/`VERCEL_TEAM_ID` requis si le token atteint plusieurs équipes ;
- un projet Vercel par artefact, domaine de production stable ;
- Build Output API v3 ;
- upload par hash ;
- Blob stores privés avec OIDC ;
- `CRON_SECRET` ;
- attente du déploiement jusqu'à **10 minutes**.

Supprimer l'artefact supprime le projet mais conserve les Blob stores.

## 5. Figma

`packages/plugins/figma/index.ts` :

- enregistre le serveur MCP distant `https://mcp.figma.com/mcp` s'il n'existe pas ;
- ajoute les skills officiels listés dans `skills-source.json` (14 skills, révision Git épinglée) ;
- lit `skills/<name>/SKILL.md` avec `gray-matter` ;
- OAuth/DCR, pas de secret client partagé ;
- pas de build ni de hook d'installation.

## 6. `plugin-browser`

`@opencode/plugin-browser` est le plugin serveur du navigateur. Le desktop fournit l'implémentation CDP via le built-in `browser`.

### Séparation

- le **serveur** possède les outils, la portée d'invocation et les permissions ;
- le **desktop** possède les onglets, CDP, le trafic capturé, les évaluations et les fichiers ;
- aucun n'importe l'implémentation de l'autre.

Le point d'entrée `src/index.ts` compose `BrowserConnection.make` et `BrowserTools.register`.

### Contrat RPC

`src/rpc.ts` définit `Browser.Operations` :

- `tabs.list/open/focus/close` ;
- `navigate/back/forward/reload/stop/frames` ;
- `snapshot/find/evaluate` ;
- `click/hover/drag/fill/select/check/press/scroll/wait/screenshot/dialog` ;
- `files.upload/drop/list/get` ;
- `console` ;
- `network.list/get` ;
- `trace.start/stop/analyze` ;
- `cpu.start/stop/analyze` ;
- `heap.snapshot/summary/query/object/compare` ;
- `lighthouse`.

### Attachement

1. le desktop s'abonne aux événements `control` ;
2. il appelle `attach` avec `version: 4` ;
3. l'appel reste ouvert pendant la durée de l'attachement ;
4. `attached` sert de barrière de disponibilité ;
5. `state`, `control`, `command`, `result` transportent l'inventaire, les ids, la commande et le résultat.

`control` ne diffuse jamais les arguments, scripts, octets ou résultats sur le flux global. Un `attach` remplacé renvoie `replaced` et n'est pas rejouable automatiquement.

### Limites

- timeout de requête **60 s** ;
- synchronisation de permissions **10 s** ;
- attente max **30 s** ;
- transferts **5 Mio** ;
- chunks de tunnel **64 Kio** ;
- `MAX_TEXT` **100 000** caractères ;
- pas de rejeu automatique (une réponse perdue ne prouve pas l'absence d'effet).

### Permissions

- chaque agent reçoit d'abord `deny` pour `browser: *` et `skill: browser` ;
- l'attachement ajoute un grant de session ;
- un hook `permission.evaluate` revérifie les règles ;
- les grants orphelins sont réconciliés au démarrage.

### Egress policy

`egress-policy.ts` classe les adresses (`public`, `loopback`, `private`, `metadata`, `reserved`) et bloque :

- hôtes de métadonnées ;
- ports de gestion (22, 23, 25, 111, 135, 137–139, 445, 2375/2376, 6443, 10250) ;
- ports locaux réservés ;
- DNS rebinding via un pin store.

Le LAN privé est refusé par défaut, sauf `OPENCODE_BROWSER_ALLOW_PRIVATE_LAN`.

### Fichiers et tunnel

- `files.ts`/`workspace.ts` : chemins d'upload locaux au serveur, fichiers confinés au workspace après `realpath` ;
- `tunnel.ts`, `stream-mux.ts`, `proxy.ts` : relaient TCP/HTTP/WebSocket via RPC authentifié, sans fallback direct ;
- le trafic d'une page atteint le réseau du serveur, y compris loopback/LAN, sans filtrage par requête.

### Skill

`skill.ts` n'est listé qu'après attachement et enseigne :

- IDs explicites ;
- snapshots ;
- recettes de debug ;
- prudence face aux données de page.

## 7. Risques

| Plugin | Risque principal |
| --- | --- |
| Cloudflare | secrets de déploiement, ressources persistantes |
| S3 | credentials AWS, suppressions d'objets |
| Vercel | secrets, projets, Blob stores |
| Figma | MCP distant, skills |
| browser | réseau du serveur, fichiers locaux, données non fiables |

Aucun ne s'active sans configuration explicite.

## 8. Bonnes pratiques

1. Épingler une révision Git.
2. Vérifier les permissions demandées.
3. Ne pas partager un token entre plugins.
4. Auditer les artefacts publics avant publication.
5. Traiter les données de page comme non fiables.
6. Ne pas exposer le LAN par défaut.

## 9. Fichiers de référence

- `packages/plugins/README.md`, `cloudflare-artifacts/index.ts`, `s3-artifacts/index.ts`, `vercel-artifacts/index.ts`, `figma/index.ts`.
- `packages/plugin-browser/src/rpc.ts`, `connection.ts`, `egress-policy.ts`, `files.ts`, `workspace.ts`, `tunnel.ts`, `stream-mux.ts`, `proxy.ts`, `skill.ts`, `README.md`.
- `packages/gui-plugins/src/main.ts` (built-in browser).
