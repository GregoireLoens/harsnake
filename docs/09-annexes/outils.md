# Référence des outils

> Outils internes enregistrés dans `packages/core/src/tool/plugin/` et `packages/core/src/codemode/tool.ts`.
> Le nom est celui vu par le modèle ; l'ID de plugin est stable mais n'est pas listé ici.

| Outil | Rôle | Permission principale |
| --- | --- | --- |
| `read` | Lire un fichier/répertoire (texte, image, PDF), pagination | `read` |
| `write` | Écrire un fichier (création/remplacement) | `edit` |
| `edit` | Remplacer une chaîne exacte | `edit` |
| `patch` | Appliquer un patch unifié | `edit` |
| `glob` | Lister des fichiers par motif | `read` |
| `grep` | Rechercher avec ripgrep | `read` |
| `cd` | Changer le répertoire de travail de la session | `read` / `external_directory` |
| `search` | Rechercher dans les sessions | `read` |
| `shell` | Exécuter une commande, streamer la sortie | `shell` |
| `execute` | Exécuter un programme Code Mode | `shell` / `execute` |
| `cancel` | Annuler un job | `task` / `shell` |
| `interrupt` | Interrompre la session courante | — |
| `subagent` | Déléguer à une session enfant | `task` |
| `question` | Poser une question structurée | `question` |
| `todowrite` | Mettre à jour la todo list | — |
| `webfetch` | Récupérer une URL | `webfetch` |
| `websearch` | Recherche web | `websearch` |
| `classify` | Classifier/scorer sans génération de texte | — |
| `generate_image` | Générer une image (job) | `task` / `image` |
| `generate_video` | Générer une vidéo (job) | `task` / `video` |
| `skill` | Activer une skill | `skill` |
| `request_secret` | Demander un secret write-only | — (flag `env_secrets`) |
| `artifact_create` | Créer un artefact | `artifact_publish` |
| `artifact_read` | Lire un artefact | `read` |
| `artifact_update` | Mettre à jour un artefact | `artifact_publish` |
| `artifact_delete` | Supprimer un artefact | `artifact_publish` |
| `list_mcp_events` | Lister les événements MCP | `mcp` |
| `list_mcp_resources` | Lister les ressources MCP | `mcp` |
| `read_mcp_resource` | Lire une ressource MCP | `mcp` |
| `worktree_create` | Créer un worktree | `edit` / `shell` |
| `worktree_list` | Lister les worktrees | `read` |
| `worktree_remove` | Supprimer un worktree | `edit` / `shell` |

## Namespaces

| Namespace | Sous-commandes |
| --- | --- |
| `automation` | `create`, `list`, `pause`, `resume`, `delete` |
| `machine` | `list`, `copy`, `move`, `forward`, `unforward` |
| `opencode` | `models` |

Un namespace ne change pas le nom vu par le modèle : l'outil est appelé comme `automation.create` (ou selon la convention du catalogue Code Mode).

## Outils `providerExecuted`

Certains providers exécutent eux-mêmes des outils (recherche native, code interpreter, etc.). OpenCode les enregistre et projette leurs résultats, mais ne les exécute pas.

## Notes

- `execute` est réservé au Code Mode.
- `read` plafonne à 2 000 lignes / 50 Kio par appel et retourne `next`.
- `shell` tronque les grosses sorties et conserve le fichier complet.
- Un outil durable peut exposer `start`/`wait`/`cancel`.
- Un outil `idempotent` peut être rejoué ; les autres jamais automatiquement.
- Les outils MCP sont préfixés par le nom du serveur.
- Les outils GUI (`tui_*`) sont exposés via le serveur MCP client, pas dans ce registre.
