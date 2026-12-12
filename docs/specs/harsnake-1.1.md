# Harsnake 1.1 — Spécification

> **Statut** : v1.0, validée pour implémentation
> **Date** : 2026-12-12
> **Portée** : Harsnake 1.1.0
> **Base** : Harsnake 1.0 implémentée et validée dans `docs/specs/harsnake-1.0.md`

---

## 1. Résumé

La 1.1 est une version **d'installation, de distribution et de documentation**. Elle ne change pas le moteur agent de la 1.0.

Objectifs :

1. **Installation clé en main** : binaire + config + provider Paseo optionnel, sans Rust ni `sudo`.
2. **Mise à jour fiable** : `harsnake self-update`, vérification SHA-256, remplacement atomique, rollback.
3. **README produit** : installation, quickstart, Paseo, update, configuration, troubleshooting.
4. **Paseo** : enregistrement du provider ACP `harsnake` **à la demande** (`--paseo`).

Le logo Harsnake reste l'identité du projet (README, releases), mais la fonctionnalité « icône custom dans Paseo » est **annulée** : pas de plugin Paseo en 1.1.

---

## 2. Périmètre

### 2.1 Must

| Domaine | Éléments |
|---|---|
| Distribution | Release GitHub `GregoireLoens/harsnake`, binaire Linux/macOS x86_64/aarch64, `SHA256SUMS` |
| Installation | `scripts/install.sh` : OS/arch, téléchargement, checksum, binaire, config, PATH, `install.json` |
| Paseo | `--paseo` enregistre le provider ACP dans `~/.paseo/config.json` (backup + reload) |
| Update | `harsnake self-update`, `--check --json`, stable uniquement, rollback |
| README | README anglais complet, logo, quickstart, install/update/Paseo/troubleshooting |
| Tests | installation propre, update, checksum invalide, rollback, liens README |

### 2.2 Should

- `harsnake doctor` (diagnostic installation/config).
- Signature des releases (GPG/minisign) en plus du SHA-256.
- Canal beta (hors 1.1).

### 2.3 Won't

- Icône custom ou plugin provider Paseo.
- Refonte du moteur agent, ACP, tools, MCP, skills ou compaction.
- `session/load`.
- Auto-update silencieux sans consentement.
- Modification du shell rc ou activation globale des plugins Paseo.
- Windows.
- Marketplace de skills.

---

## 3. Décisions structurantes

| # | Décision | Proposition | Pourquoi |
|---|---|---|---|
| D1 | Icône Paseo | **Annulée** : pas de plugin provider, pas d'icône custom en 1.1 | décision utilisateur |
| D2 | Paseo | Enregistrement du provider ACP via `agents.providers.harsnake`, **uniquement avec `--paseo`** | installation simple, sans plugin tiers |
| D3 | Distribution | GitHub Releases sur `github.com/GregoireLoens/harsnake` + archive + `SHA256SUMS` | vérifiable, sans infra |
| D4 | Installation | Script POSIX `scripts/install.sh`, sans `sudo`, sans Rust | clé en main |
| D5 | Mise à jour | `harsnake self-update`, atomique, vérifiée, rollback | Paseo peut aussi l'appeler via un provider config |
| D6 | Canal | **Stable uniquement** en 1.1 | une seule matrice de test |
| D7 | README | **Anglais uniquement**, orienté tâches, vérifié par script | public open-source |

---

## 4. Paseo

La 1.1 n'installe **pas** de plugin Paseo. Le provider est enregistré dans la config du daemon :

```json
{
  "agents": {
    "providers": {
      "harsnake": {
        "extends": "acp",
        "label": "Harsnake",
        "command": ["/home/me/.local/bin/harsnake", "acp"],
        "env": {
          "HARSNAKE_CONFIG": "/home/me/.config/harsnake/config.toml"
        },
        "enabled": true
      }
    }
  }
}
```

- **PASEO-01** : `install.sh --paseo` ajoute ou met à jour cette entrée, avec backup `config.json.harsnake-backup-<timestamp>`.
- **PASEO-02** : sans `--paseo`, aucune modification de `~/.paseo/config.json`.
- **PASEO-03** : si Paseo est absent, le script affiche la commande manuelle et continue (code 4 si `--paseo` était demandé).
- **PASEO-04** : si `python3` est absent, le script affiche le snippet à coller ; il n'édite pas le JSON.
- **PASEO-05** : après modification, `paseo reload` est exécuté ; un échec est signalé.
- **PASEO-06** : les sessions Paseo continuent d'utiliser le binaire à `INSTALL_DIR/harsnake`; aucune icône custom n'est promue.
- **PASEO-07** : `HARSNAKE_CONFIG` pointe vers la config installée, jamais vers un fichier de test.

---

## 5. Installation

### 5.1 Artefacts

Release GitHub `v1.1.0` :

```text
harsnake-v1.1.0-x86_64-unknown-linux-gnu.tar.gz
harsnake-v1.1.0-aarch64-unknown-linux-gnu.tar.gz
harsnake-v1.1.0-x86_64-apple-darwin.tar.gz
harsnake-v1.1.0-aarch64-apple-darwin.tar.gz
SHA256SUMS
```

Contenu d'un tarball :

```text
harsnake
harsnake.toml.example
README.md
LICENSE
logo/tete-serpent.png
logo/tete-serpent.svg
```

- **REL-01** : noms d'assets stables (`harsnake-v<version>-<target>.tar.gz`).
- **REL-02** : `SHA256SUMS` couvre chaque tarball.
- **REL-03** : `harsnake --version` correspond à la version de l'archive.
- **REL-04** : `scripts/release.sh` construit les archives et les checksums.
- **REL-05** : binaire Linux strippé ; macOS signé/notarié si distribution publique.
- **REL-06** : canal stable uniquement, pas de pré-release en 1.1.

### 5.2 `scripts/install.sh`

```bash
curl -fsSL https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh | sh
```

Ou :

```bash
curl -fsSL -o install.sh https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh
sh install.sh --version 1.1.0
```

- **INST-01** : détecte Linux/macOS et x86_64/aarch64 ; rejette les autres plateformes.
- **INST-02** : télécharge via HTTPS et vérifie le SHA-256 de l'archive.
- **INST-03** : installe dans `${HARSNAKE_INSTALL_DIR:-$HOME/.local/bin}` avec `chmod 755`, remplacement atomique.
- **INST-04** : crée `${XDG_CONFIG_HOME:-$HOME/.config}/harsnake/config.toml` si absent, sans écraser sauf `--force`.
- **INST-05** : ne requiert jamais `sudo` ; propose `--dir` en cas de permission refusée.
- **INST-06** : écrit `${XDG_DATA_HOME:-$HOME/.local/share}/harsnake/install.json`.
- **INST-07** : vérifie `harsnake --version` après installation.
- **INST-08** : affiche la ligne `export PATH=...` si le dossier n'est pas dans `PATH`, sans modifier le shell rc.
- **INST-09** : options `--version`, `--dir`, `--paseo`, `--no-config`, `--force`, `--dry-run`, `--quiet`, `--help`.
- **INST-10** : code 0 succès, 1 erreur, 2 usage, 3 téléchargement/checksum, 4 Paseo, 5 permission.
- **INST-11** : idempotent ; relancer met à jour le binaire et conserve la config.
- **INST-12** : `--dry-run` n'écrit rien.

---

## 6. Mise à jour

```bash
harsnake self-update --check
harsnake self-update --check --json
harsnake self-update
harsnake self-update --rollback
```

- **UPD-01** : `--check` ne télécharge rien ; exit 0 si à jour, 10 si mise à jour disponible, 1 en erreur.
- **UPD-02** : `--check --json` produit :

```json
{
  "current": "1.0.0",
  "latest": "1.1.0",
  "channel": "stable",
  "update_available": true,
  "release_url": "https://github.com/GregoireLoens/harsnake/releases/tag/v1.1.0",
  "notes_url": "https://github.com/GregoireLoens/harsnake/releases/tag/v1.1.0",
  "asset": "harsnake-v1.1.0-x86_64-unknown-linux-gnu.tar.gz"
}
```

  Avec `--json`, le code de sortie est 0 pour une vérification réussie (`update_available` porte l'information) afin d'être consommable par un script.
- **UPD-03** : HTTPS + SHA-256 vérifiés avant installation.
- **UPD-04** : téléchargement temporaire + `rename` atomique.
- **UPD-05** : ancien binaire conservé en `harsnake.old` ; `--rollback` restaure.
- **UPD-06** : ne touche jamais config, skills, workspaces ou fichiers projet.
- **UPD-07** : met à jour `install.json` après succès.
- **UPD-08** : `HARSNAKE_RELEASES_URL` permet un miroir/API de test.
- **UPD-09** : canal stable uniquement ; refuse `prerelease: true`.
- **UPD-10** : compatible avec un binaire installé hors `~/.local/bin` via `HARSNAKE_SELF_UPDATE_TARGET` (tests) et `current_exe`.
- **UPD-11** : rollback testé ; un checksum invalide laisse le binaire courant intact.

---

## 7. README

### 7.1 Structure obligatoire

```text
1. Logo + tagline + badges
2. Features
3. Install (one-liner + manuel)
4. Quick start
5. Paseo (provider config, à la demande)
6. Update
7. Configuration
8. CLI
9. ACP
10. Skills
11. MCP
12. Architecture / performances
13. Security
14. Troubleshooting
15. Development
16. Docs
17. License
```

- **README-01** : logo officiel `logo/tete-serpent.png` en haut.
- **README-02** : badges CI, release, licence, ACP.
- **README-03** : commande d'installation copiable + procédure manuelle.
- **README-04** : quickstart testé sur machine vierge, config minimale et clé API.
- **README-05** : section Paseo avec l'enregistrement `--paseo` et le snippet `agents.providers.harsnake`.
- **README-06** : section update avec `harsnake self-update`, `--check`, `--rollback`.
- **README-07** : tableau CLI et exit codes.
- **README-08** : exemples `AGENTS.md`, skills `.agents/skills`, MCP opt-in.
- **README-09** : avertissement auto-approbation + bash/MCP.
- **README-10** : troubleshooting (`not found`, auth, config, Paseo, checksum).
- **README-11** : performances mesurées et machine de référence.
- **README-12** : liens locaux valides et `scripts/check-readme.sh` en CI.
- **README-13** : anglais uniquement, pas de README.fr.
- **README-14** : installation + premier prompt en moins de 5 minutes.

---

## 8. Tests et acceptance

### 8.1 Installation

| Scénario | Attendu |
|---|---|
| Linux x86_64 propre | binaire, config, `--version` |
| `--dry-run` | aucune écriture |
| checksum corrompu | exit 3, binaire intact |
| réinstallation | config conservée |
| Paseo absent + `--paseo` | message, exit 4 |
| Paseo présent + `--paseo` | provider ajouté, backup, reload |
| sans `--paseo` | config Paseo inchangée |

### 8.2 Update

| Scénario | Attendu |
|---|---|
| 1.0 → 1.1 | version 1.1, config intacte |
| `--check --json` | JSON stable, exit 0 |
| checksum invalide | binaire courant intact |
| rollback | ancienne version restaurée |
| Paseo provider | pointe toujours vers le binaire mis à jour |

### 8.3 Non-régression 1.0

- 30 tests existants + tests update/install.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
- Paseo E2E 1.0 rejoué : provider, modèle/thinking, auto-approve, MCP, skills, compaction, cancel.
- Release ≤ 15 Mio, startup `--version` ≤ 30 ms p95, RSS ACP ≤ 30 Mio.

---

## 9. Jalons

| Jalon | Contenu | Critère |
|---|---|---|
| M1 — Packaging | release.sh, tarballs, checksums | archive Linux x86_64 vérifiée |
| M2 — Install | install.sh, config, `--paseo` | installation propre + provider Paseo |
| M3 — Update | self-update, check JSON, rollback | update 1.0 → 1.1 + rollback |
| M4 — README + release | README, check-readme, release v1.1.0 | release publiée |

---

## 10. Risques

| Risque | Impact | Mitigation |
|---|---|---|
| Script interrompu | binaire partiel | checksum + rename atomique |
| Self-update compromis | code exécuté | HTTPS, SHA-256, pas de sudo, rollback |
| Config Paseo cassée | daemon KO | backup + python3 + reload + message |
| Paseo absent | provider non enregistré | message clair, code 4 |
| README qui dérive | onboarding cassé | check-readme + quickstart CI |
| macOS non testé | install cassée | job CI/macOS ou test manuel |

---

## 11. Décisions finales

- Dépôt : `github.com/GregoireLoens/harsnake`.
- Install : `https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh`.
- Canal : `stable` uniquement.
- Paseo : provider config enregistré **à la demande** via `--paseo` ; pas de plugin, pas d'icône custom.
- README : anglais uniquement.
- Aucune question ouverte.

---

## 12. Annexes

### A. `install.json`

```json
{
  "version": "1.1.0",
  "channel": "stable",
  "installed_at": "2026-12-12T20:00:00Z",
  "install_dir": "/home/me/.local/bin",
  "config_path": "/home/me/.config/harsnake/config.toml",
  "paseo_provider": true,
  "source": "github:GregoireLoens/harsnake"
}
```

### B. Arborescence release

```text
release/
├── harsnake-v1.1.0-x86_64-unknown-linux-gnu.tar.gz
├── harsnake-v1.1.0-aarch64-unknown-linux-gnu.tar.gz
├── harsnake-v1.1.0-x86_64-apple-darwin.tar.gz
├── harsnake-v1.1.0-aarch64-apple-darwin.tar.gz
└── SHA256SUMS
```
