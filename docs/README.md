# OpenCode V2 — documentation du code source

> Corpus d'analyse du dépôt OpenCode **2.5.1** (branche `dev`, commit `37e2c6eb3414c6f841be62ad4010720801405f44`, 10 décembre 2026).
> Tous les chemins cités sont relatifs à la racine du dépôt analysé (`/tmp/opencode-src`).

## Pourquoi ce corpus

OpenCode est distribué comme un monorepo TypeScript/Bun (avec des binaires Rust et des applications SolidJS). Plutôt que de décompiler un binaire, ce corpus part des **sources réelles** : il décrit l'architecture, les contrats, les services, les flux et les clients, package par package, sans omettre les zones expérimentales.

Il s'adresse à trois publics :

- **Contributeur** : comprendre où vit une fonctionnalité, quelles couches elle traverse et quels contrats elle doit respecter.
- **Intégrateur** : utiliser le serveur HTTP, le SDK, les plugins, MCP ou Code Mode sans dépendre de détails internes.
- **Curieux technique** : obtenir une carte complète d'un agent de codage moderne (sessions durables, streaming, outils, permissions, providers, UI terminal/web/desktop).

## Carte du corpus

**56 documents, ≈ 9 400 lignes** couvrant l'ensemble des packages, contrats, flux et surfaces expérimentales.

| Dossier | Contenu |
| --- | --- |
| [`00-synthese.md`](00-synthese.md) | Synthèse exécutive, chiffres, carte mentale, ce qui distingue OpenCode V2 |
| [`01-architecture/`](01-architecture/) | Vue d'ensemble, packages et dépendances, modèle Location/Instance, bootstrap, événements |
| [`02-contrats/`](02-contrats/) | Schémas, protocole HTTP, événements de session, configuration, stockage SQLite |
| [`03-core/`](03-core/) | Le runtime : sessions, runner, compaction, outils, permissions, providers, MCP, plugins, Code Mode, etc. |
| [`04-server/`](04-server/) | Serveur HTTP, routes, middlewares, auth, SSE/WebSocket/push |
| [`05-clients/`](05-clients/) | CLI TypeScript, CLI Rust, TUI, app web, desktop, SDK, ACP |
| [`06-extensibilite/`](06-extensibilite/) | SDK plugin, plugins externes, plugins GUI |
| [`07-flux/`](07-flux/) | Flux de bout en bout : session, outil/permission, provider/compaction, MCP/plugins |
| [`08-build-release/`](08-build-release/) | Build, packaging, tests/qualité, release/update/distribution |
| [`09-annexes/`](09-annexes/) | Glossaire, référence des packages, endpoints, événements, outils, options de config |

## Ordre de lecture conseillé

1. **Synthèse** puis **vue d'ensemble** : la carte en dix minutes.
2. **Location/Instance** et **cycle de vie** : le socle de compréhension du runtime.
3. **Session** puis **runner** : le cœur fonctionnel.
4. **Outils**, **permissions**, **providers** : les trois boucles qui font tourner un agent.
5. **Serveur** puis **clients** : comment tout cela devient un produit.
6. **Flux transverses** : pour recoller les morceaux.
7. **Annexes** : à consulter au besoin.

## Conventions

- Les **identifiants, noms de fichiers, types et chemins** restent en anglais ; la prose est en français.
- « **Location** » désigne un répertoire de travail (éventuellement rattaché à un workspace) ; « **Instance** » désigne le graphe de services compilé pour une Location.
- « **Session** » est l'unité de conversation durable ; un **Step** est un appel modèle unique ; un **turn** (au sens produit) regroupe les steps d'une promotion de prompt jusqu'au retour à l'inactivité.
- Les blocs `⚠️ expérimental` signalent une surface marquée `experimental` dans le code.
- Les chemins sont cités entre backticks. Quand un comportement est déduit plutôt que lu explicitement, la phrase le précise.

## État et limites

- Le corpus décrit **2.5.1**. La CLI installée localement peut être plus ancienne (par exemple 2.4.5) : certains endpoints ou options récents peuvent ne pas y exister.
- Les packages `packages/lab`, `packages/simulation`, `packages/data/*` et `services/*` sont des outils internes, de test ou des sites : ils sont couverts comme périphérie, pas comme surface produit.
- Aucun secret, token ou identifiant réel n'est reproduit.
