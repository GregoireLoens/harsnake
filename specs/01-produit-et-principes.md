# 01 — Produit et principes

## 1. Vision

Un agent de codage **personnel**, **rapide à démarrer**, **léger à exécuter**, **économe en tokens**, qui s'intègre dans Paseo comme un agent ACP parmi d'autres.

Harsnake ne cherche pas à être un produit grand public. Il cherche à être :

- le harnais qu'un développeur expérimenté peut lire en une soirée ;
- un agent fiable sur des modèles open source de 7B à 100B+ ;
- une base qui survit aux changements de modèles et de providers ;
- un composant qui ne duplique pas ce que Paseo fait déjà.

## 2. Utilisateurs

### Primaire

Développeur solo, utilisateur intensif de Paseo, qui :

- lance plusieurs agents par jour sur des projets différents ;
- utilise des modèles open source cloud (DeepSeek, Qwen, GLM, Kimi, gpt-oss…) et locaux (vLLM, Ollama, llama.cpp, LM Studio) ;
- paie ses tokens ou partage un GPU ;
- veut des sessions qui survivent aux coupures ;
- n'utilise pas la TUI d'OpenCode.

### Secondaire

- Utilisateur qui veut un agent ACP minimal dans un autre client (Zed, Neovim, émulateur).
- Développeur qui veut forker Harsnake pour un usage spécialisé.

## 3. Cas d'usage

| Cas | Exigence |
| --- | --- |
| Explorer un dépôt | `glob`/`grep` rapides, réponses courtes |
| Corriger un bug | `read` ciblé, `edit` exact, tests via `shell` |
| Ajouter une fonctionnalité | plan court, modifications, vérification |
| Reprendre une session | `session/load`, historique et contexte restaurés |
| Travailler sur deux projets | une session par `cwd`, instances séparées |
| Utiliser un modèle local 32k | budget de contexte strict, pas de prompt géant |
| Utiliser un modèle cloud 128k | compaction et cache, pas de gaspillage |
| Déléguer une exploration | sous-agent `explore` avec budget |
| Brancher un serveur MCP | outils découverts à la demande |
| Laisser tourner un agent | annulation propre, reprise après crash |

## 4. Killer features conservées

1. **Sessions durables** : inbox, claim, reprise après crash, journal.
2. **Streaming** : texte, raisonnement, appels d'outils, permissions.
3. **Boucle d'outils fiable** : input validé, permissions, troncature, erreurs lisibles.
4. **Compaction** : résumé structuré, queue récente conservée.
5. **MCP** : outils externes, mais chargés à la demande.
6. **Sous-agents** : délégation avec budget et isolation.
7. **Skills** : connaissances chargées à la demande.
8. **Multi-provider** : OpenAI-compatible d'abord, adaptateurs ensuite.
9. **Permissions** : demandes ACP, règles locales, approbations.
10. **Code Mode** : optionnel, pour les tâches qui gagnent à être programmées.

## 5. Non-buts

- Remplacer Paseo.
- Être un serveur multi-clients.
- Avoir une UI propre.
- Gérer des workspaces, worktrees, machines ou terminaux persistants.
- Publier des artefacts cloud.
- Envoyer des notifications push.
- Supporter tous les providers dès le jour 1.
- Être compatible byte-for-byte avec OpenCode.
- Reproduire les 44 groupes HTTP.
- Supporter les plugins GUI.
- Faire du multi-utilisateur ou du multi-tenant.

## 6. Principes d'architecture

### P-001 — ACP est la seule frontière

Aucun client ne parle HTTP à Harsnake. Le process est lancé par le client, parle ACP sur stdio, et meurt avec lui. Cela supprime :

- l'auth, les cookies, le CORS ;
- le service local, les ports, les mots de passe ;
- SSE, WebSocket, push ;
- le client HTTP généré, OpenAPI, le codegen.

### P-002 — Core est un moteur, pas un produit

On réutilise les services Core qui portent la valeur : sessions, runner, outils, permissions, providers, compaction, MCP, SQLite. On ne réutilise pas les services produit : serveur, UI, desktop, workspaces, artefacts.

### P-003 — Le client fournit le contexte

ACP fournit :

- `cwd` : la racine de travail ;
- `mcpServers` : les serveurs MCP de la session ;
- `clientCapabilities` : ce que le client sait faire (fs, terminal, elicitation, compaction) ;
- les permissions : l'utilisateur répond via le client.

Harsnake ne redemande pas ces informations dans sa propre config.

### P-004 — Le disque est la mémoire

Les sorties d'outils, les snapshots, les résumés et les sessions vivent sur disque. Le contexte du modèle ne contient que ce qui est nécessaire maintenant.

### P-005 — Un token doit acheter du signal

Chaque section du prompt a un budget. Les répétitions, les métadonnées inutiles, les fichiers entiers et les outils non utilisés sont supprimés.

### P-006 — Le modèle est faillible

Les outils valident leurs entrées, les erreurs sont des résultats lisibles, les sorties sont bornées, et le runner ne suppose jamais qu'un modèle a bien appelé un outil.

### P-007 — Le crash est normal

Un process peut être tué par le client, par un OOM, par un redémarrage. Les sessions doivent reprendre sans perdre un prompt accepté.

### P-008 — Pas de sandbox magique

Harsnake exécute des commandes avec les privilèges de l'utilisateur. La sécurité repose sur :

- les permissions ACP ;
- la validation des chemins ;
- la politique de commandes ;
- la transparence des actions.

Il ne prétend pas isoler un code malveillant.

### P-009 — Mesurer avant d'optimiser

Chaque requête produit un **token ledger** : système, outils, instructions, historique, sorties d'outils, sortie modèle, cache. Sans mesure, pas de régression acceptée.

### P-010 — Une seule personne doit pouvoir tout lire

Le code et les specs doivent rester compréhensibles. Pas de framework interne, pas d'abstraction spéculative, pas de plugin system avant d'en avoir besoin.

## 7. Contraintes

### Modèles open source

- Fenêtres de 8k à 128k, souvent 32k.
- Tokenizers variés (Qwen, Llama, DeepSeek, GLM…).
- Tool calling inégal : certains modèles préfèrent JSON, d'autres XML, d'autres des appels natifs.
- Reasoning parfois séparé (`reasoning_content`), parfois inline.
- Prefix caching disponible sur vLLM/llama.cpp, pas toujours.
- Les longs prompts dégradent la qualité plus vite que sur les modèles frontières.

### Paseo

- Lance un process par agent/workspace.
- Fournit `cwd` et `mcpServers` via ACP.
- Peut exposer des capabilities ACP (fs, terminal, elicitation, compaction) : à vérifier.
- Gère les permissions et l'UI.
- Gère les workspaces et les terminaux : ne pas dupliquer.

### Mono-développeur

- Pas de SLA.
- Pas de migration complexe.
- Priorité à la lisibilité et à la réparabilité.
- Les dépendances doivent être peu nombreuses et stables.

## 8. Métriques de succès

### Fonctionnelles

| Métrique | Cible |
| --- | --- |
| Session ACP créée et prompt exécuté | 100 % des cas de test |
| Reprise après kill -9 | session reprise, aucun prompt perdu |
| Permission refusée | tool call en erreur, session continue |
| Fork | historique copié jusqu'au point demandé |
| Load | historique et modèle restaurés |
| MCP | 3 serveurs, outils découverts à la demande |

### Tokens

| Métrique | Cible |
| --- | --- |
| System prompt | < 800 tokens |
| Définitions d'outils MVP | < 1 500 tokens |
| Sortie d'outil par défaut | < 6 000 caractères |
| Historique avant compaction | 70–75 % du budget |
| Cache hit (préfixe stable) | > 50 % sur les providers qui le supportent |
| Appels annexes (titre, résumé) | 0 par défaut |

### Performance

| Métrique | Cible |
| --- | --- |
| Démarrage du process | < 300 ms |
| Premier token (provider local) | dépend du modèle, pas du harnais |
| Overhead Harsnake par step | < 50 ms hors réseau |
| Mémoire au repos | < 150 Mo |
| Base SQLite par session | < 5 Mo pour 100 messages |

### Fiabilité

| Métrique | Cible |
| --- | --- |
| Crash pendant un step | reprise sans doublon d'outil non idempotent |
| Écriture SQLite concurrente | pas de corruption, busy_timeout |
| Annulation | < 5 s pour les outils coopératifs |
| Fuite de process | zéro processus enfant orphelin |

## 9. Vocabulaire

| Terme | Définition |
| --- | --- |
| **Session** | conversation durable identifiée par un `ses_...`. |
| **Turn** | un prompt jusqu'à l'inactivité. |
| **Step** | un appel modèle. |
| **Inbox** | file durable des prompts admis. |
| **Claim** | marqueur d'exécution en cours, pour la reprise. |
| **Tool output store** | stockage disque des sorties volumineuses. |
| **Token ledger** | décomposition des tokens par section. |
| **CoreHost** | hôte qui compile les services Core globaux. |
| **Location** | un `cwd` ACP. |
| **Instance** | graphe Core compilé pour une Location. |
| **ACP** | Agent Client Protocol. |
| **Paseo** | client ACP principal. |

## 10. Critères d'acceptation du produit

1. Paseo peut lancer `harsnake acp`, créer une session, envoyer un prompt et recevoir un stream.
2. Un `kill -9` pendant un step ne perd pas le prompt ; la session reprend au prochain lancement.
3. Un modèle OpenAI-compatible local (vLLM/Ollama) fonctionne sans adaptateur spécifique.
4. Le token ledger est visible dans les logs de debug.
5. Une sortie de 1 Mo ne fait pas exploser le contexte.
6. Un serveur MCP de 50 outils n'ajoute pas 10k tokens au prompt initial.
7. Un refus de permission ne tue pas la session.
8. Le process n'écrit jamais autre chose que du JSON-RPC sur stdout.
9. Aucun port réseau n'est ouvert.
10. Les specs permettent à une seule personne de reproduire le comportement.
