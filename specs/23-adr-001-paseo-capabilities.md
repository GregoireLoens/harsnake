# ADR-001 — Capacités ACP de Paseo 0.18.2

- **Statut** : accepté
- **Date** : 2026-12-10
- **Décideur** : Harsnake
- **Remplace** : Q-005 de `18-decisions-ouvertes.md`

## 1. Contexte

Harsnake doit savoir ce que Paseo sait faire à travers ACP avant de choisir :

- d'exécuter les commandes shell localement ou via le client ;
- d'accéder aux fichiers localement ou via le client ;
- de garder ou non un démon PTY.

La question ouverte Q-005 était : « Paseo expose-t-il `fs/*` et `terminal/*` ? »

## 2. Vérification

Paseo **0.18.2** est installé localement :

```text
/home/gloens/.local/opt/paseo/0.18.2/Paseo.bin
/home/gloens/.local/opt/paseo/0.18.2/resources/app.asar
```

L'`app.asar` contient l'implémentation ACP. Les chaînes extraites montrent :

```js
const BASE_ACP_CLIENT_CAPABILITIES = {
  fs: {
    readTextFile: false,
    writeTextFile: false,
  },
  terminal: true,
}
```

et les méthodes client ACP :

```text
fs/read_text_file
fs/write_text_file
terminal/create
terminal/output
terminal/wait_for_exit
terminal/kill
terminal/release
session/request_permission
session/update
```

### Interprétation

| Capacité | Valeur par défaut | Conséquence |
| --- | --- | --- |
| `terminal` | `true` | Paseo peut exécuter une commande dans un terminal et en récupérer la sortie. |
| `fs.readTextFile` | `false` | Paseo ne lit pas les fichiers pour l'agent par défaut. |
| `fs.writeTextFile` | `false` | Paseo n'écrit pas les fichiers pour l'agent par défaut. |

Les capabilities peuvent être surchargées par un profil de provider Paseo, mais **le défaut 0.18.2** est celui ci-dessus.

## 3. Décision

### D-011 — Shell via terminal ACP par défaut

Quand `clientCapabilities.terminal === true` :

- l'outil `shell` utilise `terminal/create` ;
- il attend via `terminal/wait_for_exit` ;
- il lit la sortie via `terminal/output` ;
- il tue via `terminal/kill` en cas de timeout ou d'annulation ;
- il libère via `terminal/release` ;
- le client affiche le terminal.

Sinon, Harsnake utilise un fallback local (`Bun.spawn`) si `tools.shell.mode = "local"` ou `"auto"`.

### D-012 — Filesystem local par défaut

Quand `fs.readTextFile`/`fs.writeTextFile` sont faux :

- `read`, `write`, `edit`, `glob`, `grep` utilisent le FS local sandboxé ;
- aucune dépendance à `fs/*` ACP ;
- les permissions Harsnake restent obligatoires.

Si un profil Paseo active les deux capabilities, Harsnake PEUT déléguer `read`/`write`/`edit` via `fs/*` (config `tools.fs = "client"`), mais le défaut reste local.

### D-013 — Pas de démon PTY

Le démon `opencode-pty` / `process-daemon` n'est pas utilisé par défaut :

- le terminal est géré par Paseo ;
- Harsnake n'a pas besoin de PTY persistant ;
- le fallback local est un simple `Bun.spawn`, pas un démon.

## 4. Conséquences

### Positives

- Suppression de `process-daemon`, du protocole PTY v9 et du handoff.
- Moins de code de gestion de processus.
- Meilleure intégration Paseo : l'utilisateur voit la commande dans son terminal.
- Le client peut appliquer ses propres règles de terminal.

### Négatives

- Dépendance au comportement terminal de Paseo.
- Le `background` shell n'est pas garanti via ACP : MVP sans background, ou fallback local.
- La sortie peut être limitée par le client : prévoir un stockage local si nécessaire.
- Un client sans terminal doit utiliser le fallback local.

### Configuration

```jsonc
{
  "tools": {
    "shell": {
      "mode": "auto",          // "auto" | "client" | "local"
      "maxOutputChars": 8000,
      "timeoutMs": 120000
    },
    "fs": {
      "mode": "local"          // "local" | "client"
    }
  }
}
```

`auto` = client si `terminal: true`, sinon local.

## 5. Implémentation

### `shell`

```text
create terminal
  ├─ command, args, cwd, env
  ├─ terminal/create → terminalId
  ├─ terminal/wait_for_exit
  ├─ terminal/output → stdout/stderr
  ├─ terminal/release
  └─ retour { exitCode, output, durationMs }
```

- timeout : `terminal/kill`, puis `terminal/output`, puis `release` ;
- annulation : idem ;
- sortie : tronquée à `maxOutputChars`, stockée localement si dépassement ;
- `background` : non supporté via ACP au MVP ; `UNSUPPORTED` ou fallback local explicite.

### `read` / `write` / `edit`

- local par défaut ;
- `tools.fs = "client"` seulement si `readTextFile` et `writeTextFile` sont vrais ;
- `glob`/`grep` restent locaux (pas d'équivalent ACP).

## 6. Vérification reproductible

```bash
strings -n 5 ~/.local/opt/paseo/0.18.2/resources/app.asar \
  | grep -A 8 'BASE_ACP_CLIENT_CAPABILITIES'
```

Attendu :

```text
fs: { readTextFile: false, writeTextFile: false }
terminal: true
```

```bash
strings -n 5 ~/.local/opt/paseo/0.18.2/resources/app.asar \
  | grep -E 'terminal/(create|output|wait_for_exit|kill|release)'
```

Attendu : les cinq méthodes.

## 7. Risques

| Risque | Mitigation |
| --- | --- |
| Paseo change ses capabilities | lire `initialize` à l'exécution, ne pas coder en dur |
| Terminal indisponible | fallback local `Bun.spawn` |
| Sortie terminal limitée | stockage local + troncature |
| Commande interactive | pas de PTY interactif au MVP ; commande non interactive |
| Timeout non respecté | `terminal/kill` + `release` |
| Client malveillant | le client est déjà de confiance ; permissions Harsnake |

## 8. Suites

- [x] Tester `terminal/create` + `wait_for_exit` + `output` avec Paseo.
- [ ] Vérifier le code de sortie de façon stable dans les logs Paseo.
- [ ] Vérifier la taille de sortie.
- [ ] Vérifier `terminal/kill` sur timeout.
- [x] Vérifier `fs` local.
- [x] Vérifier le fallback local sans terminal.
- [ ] Mettre à jour `03-acp.md`, `07-tools-reference.md`, `13-configuration.md`.

Test automatisé : `test/acp-paseo.test.ts` démarre un daemon Paseo 0.18.2 dans un home
temporaire, déclare Harsnake comme provider ACP, exécute un prompt qui appelle `shell`
puis `write`, répond aux deux permissions via `paseo permit allow`, et vérifie le
terminal, le code de sortie, le fichier écrit et le message final. Le test est ignoré
si Paseo 0.18.2 n'est pas installé.
