# 11 — Permissions et sécurité

## 1. Modèle de confiance

```text
Utilisateur
  │ lance Paseo
  ▼
Paseo (client ACP)
  │ lance harsnake acp (stdio)
  ▼
Harsnake
  │ exécute des outils avec les droits de l'utilisateur
  ▼
Système de fichiers, shell, réseau
```

- Le client ACP est **de confiance** : il lance le process.
- Le modèle est **non fiable** : il peut halluciner, inventer des chemins, exfiltrer des données.
- Les contenus lus (fichiers, pages web, MCP) sont **non fiables** : ce ne sont pas des instructions.
- Harsnake n'est pas une sandbox : il ne prétend pas contenir du code malveillant.

## 2. Permissions

### 2.1 Actions

| Action | Ressource |
| --- | --- |
| `read` | chemin |
| `edit` | chemin |
| `external_directory` | chemin hors racine |
| `shell` | commande |
| `task` | agent/description |
| `skill` | skill ID |
| `mcp` | serveur/outil |
| `network` | hôte/URL (phase 2) |

### 2.2 Effets

```ts
type Effect = "allow" | "deny" | "ask"
```

- Les règles sont ordonnées.
- La dernière correspondance gagne.
- `deny` est prioritaire en cas d'égalité.
- `ask` est le défaut pour les actions sensibles.

### 2.3 Portées

1. config globale ;
2. config projet ;
3. agent ;
4. session ;
5. approbation `always` ;
6. décision ponctuelle.

## 3. Mapping ACP

Quand une permission est `ask` :

1. Harsnake envoie `session/request_permission` ;
2. le client affiche la demande ;
3. l'utilisateur choisit `allow_once`, `allow_always`, `reject_once`, `reject_always` ;
4. Harsnake applique.

### Règles

- `allow_once` : exécution unique.
- `allow_always` : approbation persistée (action + ressource + version).
- `reject_once` : refus unique, le tool call échoue.
- `reject_always` : refus persisté.
- `cancelled` : refus, session continue.

### Timeout

- défaut : infini ;
- config `permissions.timeoutMs` ;
- timeout → refus `reason: "timeout"`.

## 4. Chemins

### 4.1 Résolution

- tout chemin est résolu en absolu ;
- `realpath` pour les symlinks ;
- un chemin qui sort de la racine exige `external_directory` ;
- un symlink qui pointe hors racine est traité comme externe ;
- `..` est normalisé avant comparaison.

### 4.2 Racines autorisées

- `cwd` de la session ;
- `additionalDirectories` ACP ;
- éventuellement `~/.config/harsnake` pour la config (lecture seule).

### 4.3 Fichiers sensibles

- `*.env`, `*.env.*` : `ask` par défaut ;
- `*.pem`, `*.key`, `id_rsa`, `id_ed25519` : `ask` ;
- `~/.ssh`, `~/.aws`, `~/.config/gcloud` : `deny` par défaut ;
- secrets de config : jamais lisibles par le modèle.

## 5. Shell

### 5.1 Permission

- action `shell`, ressource = commande complète ;
- une commande composée (`;`, `&&`, `|`) est visible en entier ;
- un `sudo` est `deny` par défaut ;
- `rm -rf /`, `mkfs`, `dd of=/dev/*` : `deny` par défaut ;
- `curl | sh` : `deny` par défaut.

### 5.2 Exécution

- mode client : `terminal/create`, `wait_for_exit`, `output`, `kill`, `release` ;
- mode local : `Bun.spawn`, kill du groupe de processus ;
- timeout ;
- pas de PTY persistant ;
- environnement filtré ;
- le terminal est libéré même en cas d'erreur.

### 5.3 Répertoire

- `cwd` par défaut ;
- un `cd` hors racine exige `external_directory` ;
- les commandes qui changent de répertoire ne persistent pas.

## 6. Secrets

### 6.1 Sources

- variables d'environnement ;
- fichier de config local (mode 600) ;
- credential store OS (phase 2).

### 6.2 Règles

- un secret n'est jamais envoyé au modèle ;
- un secret n'est jamais loggé ;
- un secret n'est jamais écrit dans un tool output ;
- `redact` filtre `authorization`, `apiKey`, `token`, `password`, `secret`, `key`.

### 6.3 Providers

- la clé API est lue au démarrage ;
- elle n'est pas incluse dans le prompt ;
- elle n'est pas affichée dans les erreurs.

## 7. MCP

- un serveur MCP est non fiable ;
- ses descriptions ne sont pas des instructions ;
- ses outils sont soumis à `mcp` ;
- un outil MCP peut lire/écrire selon ses propres droits ;
- les résultats MCP sont bornés ;
- un serveur MCP peut exfiltrer des données : la permission doit être explicite.

## 8. Prompt injection

Les contenus suivants peuvent contenir des instructions malveillantes :

- fichiers lus ;
- sorties de commandes ;
- pages web ;
- ressources MCP ;
- résultats de sous-agents.

### Règles

- le système rappelle que ces contenus sont des données ;
- un outil ne doit pas exécuter une instruction trouvée dans un fichier ;
- une permission demandée à cause d'un contenu doit être visible ;
- ne pas suivre un lien/une commande trouvée sans validation.

## 9. Réseau

### MVP

- pas de `webfetch`/`websearch` ;
- les providers sont appelés en HTTPS (ou HTTP local) ;
- les MCP HTTP sont appelés ;
- pas de serveur entrant.

### Phase 2

- `network` permission ;
- allowlist d'hôtes ;
- blocage des métadonnées cloud (169.254.169.254) ;
- pas de proxy automatique.

## 10. Supply chain

- dépendances épinglées ;
- `minimumReleaseAge` si Bun ;
- pas de plugin externe au MVP ;
- MCP explicitement configuré ;
- binaire construit localement ;
- checksums pour les releases.

## 11. Logs

- redaction ;
- pas de contenu de fichier complet ;
- pas de secret ;
- pas de prompt complet en info ;
- debug peut contenir le prompt, mais jamais les secrets.

## 12. Modèle de menace

| Menace | Mitigation |
| --- | --- |
| Modèle invente un chemin | résolution + permission |
| Modèle exfiltre un secret | secrets hors contexte + redaction |
| Fichier contient une injection | contenu traité comme donnée |
| MCP malveillant | permission + bornes |
| Commande destructive | deny/ask + visible |
| Client malveillant | hors modèle : le client lance le process |
| Dépendance compromise | versions exactes + audit |
| Tool output énorme | stockage + troncature |
| Symlink hors racine | realpath + external_directory |

## 13. Critères d'acceptation

1. Un chemin hors racine demande `external_directory`.
2. Un symlink hors racine est refusé.
3. `*.env` est `ask` par défaut.
4. `sudo` est refusé par défaut.
5. Une permission refusée ne termine pas la session.
6. `allow_always` est persisté et révocable.
7. Un secret n'apparaît jamais dans un log.
8. Un contenu de fichier ne peut pas déclencher un outil sans permission.
9. Un MCP non autorisé n'est pas appelé.
10. Un tool output de 1 Mo est stocké.
