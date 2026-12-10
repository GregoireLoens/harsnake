# Artefacts, blobs, identités et intégrations

## 1. Artefacts

`packages/core/src/artifact.ts` expose `@opencode/Artifact`. Un artefact est un contenu versionné, servi par HTTP, généralement produit par un outil ou Code Mode.

### Cycle

- `create` / `update` : écrivent les fichiers dans `<data>/artifacts/<id>` puis publient ;
- `get` / `info` : lisent les métadonnées ;
- `remove` : nettoie les fichiers et la ligne ;
- `providers` : capacités des providers d'artefacts ;
- `prompts` : prompts associés ;
- `readLocalFile` : sert une vue locale.

### Modèle

`Artifact.ID` (`art_`), métadonnées, provider, audiences, version. Les artefacts peuvent être :

- **publics** (Cloudflare, S3, Vercel) ;
- **locaux** (servis par le serveur) ;
- **protégés** (policy `artifact_publish`).

### API

```text
GET    /api/experimental/artifacts
POST   /api/experimental/artifacts
GET    /api/experimental/artifacts/:artifactID
PATCH  /api/experimental/artifacts/:artifactID
DELETE /api/experimental/artifacts/:artifactID
GET    /api/experimental/artifacts/:artifactID/view/*
GET    /api/experimental/artifacts/providers
```

Outils : `artifact_create`, `artifact_read`, `artifact_update`, `artifact_delete`.

### Plugins de providers

`packages/plugins/cloudflare-artifacts`, `s3-artifacts`, `vercel-artifacts` implémentent des providers externes. Ils sont **opt-in**, installables depuis Git, et ne sont pas bundlés avec OpenCode. Leurs artefacts sont publics par défaut ; la suppression d'un artefact ne supprime pas toujours les ressources cloud sous-jacentes.

## 2. Blob store

`packages/core/src/blob-store.ts` expose `@opencode/BlobStore` : stockage **content-addressed** (SHA-256) partagé par les médias, sessions et artefacts.

### Modèle

- `blob_v2` : hash, taille, MIME, date ;
- `blob_ref_v2` : type de propriétaire, identifiant, hash ;
- octets : `<data>/blobs/<hash>`, en lecture seule.

### Flux

1. `stage` écrit les octets avant la transaction ;
2. `write` crée le blob et sa référence ;
3. `get`/`read` servent par hash ou ID ;
4. `release` diffère la suppression jusqu'à ce qu'aucune référence ne pointe le hash ;
5. `supported` est faux sur les runtimes sans disque (Workerd).

### API

```text
POST /api/experimental/blob
GET  /api/experimental/blob/:blobID
GET  /api/experimental/blob/:blobID/content
```

Les médias peuvent être renvoyés comme références `media:<hash>` et lus via l'API. `MAX_MEDIA_BYTES = 256 Mio` côté app.

## 3. Credentials

`packages/core/src/credential.ts` expose `@opencode/Credential` :

- stockage des credentials OAuth/clé/externe par intégration ;
- `all`, `list`, `get` ;
- `refresh` sérialisé par flock (un seul refresh à la fois, résultat partagé) ;
- `activate`, `remove` ;
- compatibilité avec l'ancien format (`CredentialLegacy`) ;
- table `credential`.

Un credential n'est jamais renvoyé au client ni loggé. Les tokens expirés sont rafraîchis à l'approche de l'expiration.

## 4. Identités

`packages/core/src/identity.ts` expose `@opencode/Identity` :

- résout une identité configurée (`identities`) ;
- obtient un token (renouvelé à l'expiration) ;
- remplace les placeholders `{identity:<id>}` dans les headers ;
- normalise `Authorization` (`bearer`) ;
- désactivé si le flag `identities` est off.

Cas d'usage : un provider d'entreprise, un serveur MCP distant, une intégration qui exigent un token d'identité plutôt qu'une clé statique.

## 5. Intégrations

`packages/core/src/integration.ts` expose `@opencode/Integration` :

- décrit les intégrations (OAuth, commande, clé, externe) ;
- résout les connexions (`credential:<id>` ou `env:<name>`) ;
- démarre les tentatives OAuth/commande ;
- publie les changements ;
- s'appuie sur `Credential` pour les tokens.

### API

```text
GET  /api/integration
GET  /api/integration/:integrationID
POST /api/integration/connect/oauth
GET  /api/integration/connect/oauth/:attemptID
POST /api/integration/connect/oauth/:attemptID/complete
POST /api/integration/connect/command
GET  /api/integration/connect/command/:attemptID
POST /api/integration/connect/key
POST /api/integration/connect/external
GET  /api/experimental/integration/wellknown
```

Policies : `integration.connect`, `integration.use`.

## 6. Secrets d'environnement

`packages/core/src/env-secret/` et le flag `env_secrets` :

- stockage write-only dans `env_secret` ;
- l'outil `request_secret` demande une valeur à l'utilisateur ;
- la valeur n'est jamais renvoyée au modèle ;
- utilisable par un shell ou un provider sans exposer le secret dans la conversation ;
- suppression et rotation explicites.

## 7. Comptes

`packages/core/src/account/sql.ts` ne fournit que le schéma :

- `account` ;
- `account_state` (`active_account_id`, `active_org_id`) ;
- `control_account` (legacy).

Il n'y a pas de service `Account` dans Core : la gestion applicative est ailleurs (console/intégration). Ne pas supposer une API de compte.

## 8. Well-known

`packages/core/src/wellknown/` découvre des documents `.well-known` (console, intégrations) et les injecte dans la config comme documents de plus basse priorité que les policies managées mais au-dessus des fichiers globaux. Une policy peut verrouiller une intégration `well-known`.

## 9. Invariants

1. Un blob n'est supprimé que sans référence.
2. Un artefact a un provider et une politique de publication.
3. Un credential n'est jamais sérialisé vers le client.
4. Une identité expirée est rafraîchie ou l'appel échoue explicitement.
5. Un secret d'environnement est write-only.
6. Une intégration connectée mais refusée par policy reste inutilisable.

## 10. Fichiers de référence

- `packages/core/src/artifact.ts`, `artifact/*`, `blob-store.ts`, `blob-store/sql.ts`.
- `packages/core/src/credential.ts`, `credential/sql.ts`, `identity.ts`, `identity/*`.
- `packages/core/src/integration.ts`, `integration/connection.ts`, `env-secret/`, `account/sql.ts`, `wellknown/`.
- `packages/schema/src/artifact.ts`, `credential.ts`, `identity.ts`, `integration.ts`, `env-secret.ts`.
- `packages/protocol/src/groups/artifact.ts`, `blob.ts`, `credential.ts`, `integration.ts`, `env-secret.ts`.
- `packages/plugins/*-artifacts/`.
