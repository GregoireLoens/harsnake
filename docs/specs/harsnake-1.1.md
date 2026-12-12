# Harsnake 1.1 — Spécification

> **Statut** : v1.0, validée pour implémentation
> **Date** : 2026-12-12
> **Portée** : Harsnake 1.1.0
> **Base** : Harsnake 1.0 implémentée et validée dans `docs/specs/harsnake-1.0.md`

---

## 1. Résumé

La 1.1 est une version **d'installation, de distribution et d'identité**, pas une refonte du harnais.

Trois objectifs :

1. **Logo Harsnake dans Paseo** : le provider Harsnake doit afficher l'icône officielle au lieu de l'icône ACP générique.
2. **Installation et mise à jour clé en main** : un script d'installation sans Rust, et une mise à jour atomique, vérifiée et réversible.
3. **README de qualité produit** : un README qui permet à un nouvel utilisateur d'installer, configurer, utiliser et mettre à jour Harsnake sans lire la spec.

La 1.1 ne change pas les capacités agent de la 1.0 : CLI, ACP, auto-approbation, modèles/thinking, tools, MCP, skills et compaction restent identiques.

---

## 2. Périmètre

### 2.1 Must

| Domaine | Éléments |
|---|---|
| Paseo | Plugin provider Paseo avec `icon.svg`, logo visible dans le sélecteur de provider et les agents ; installation à la demande |
| Distribution | Release GitHub avec binaires Linux/macOS x86_64/aarch64, checksums SHA-256, archive du plugin Paseo |
| Installation | `scripts/install.sh` : détection OS/arch, téléchargement, vérification, binaire, config, plugin Paseo, PATH |
| Mise à jour | `harsnake self-update` + `--check --json`, remplacement atomique, rollback, mise à jour du plugin Paseo |
| README | README produit complet, logo, quickstart, installation, Paseo, update, troubleshooting |
| Tests | installation propre, update depuis 1.0, checksum invalide, rollback, icône Paseo, liens README |

### 2.2 Should

- `harsnake doctor` (diagnostic installation/config/Paseo) si le temps.
- Publication npm du plugin Paseo (`@gloens/paseo-harsnake`) en plus du répertoire local.
- Signature des releases (GPG ou minisign) en plus du SHA-256.
- Mise à jour différentielle (non prioritaire).

### 2.3 Won't

- Refonte du moteur agent, des tools, du protocole ACP ou de la compaction.
- `session/load` (reste hors scope, comme en 1.0).
- Auto-update silencieux sans consentement.
- Modification automatique du shell rc ou des réglages Paseo `pluginsEnabled`.
- Windows.
- Marketplace/installation de skills.

---

## 3. Décisions structurantes

| # | Décision | Proposition | Pourquoi |
|---|---|---|---|
| D1 | Icône Paseo | Passer par un **plugin provider Paseo** (`runAcpProvider` + `icon: "icon.svg"`), pas par `agents.providers.harsnake` | la config ACP générique ne permet pas d'icône custom ; le plugin expose aussi `installation` |
| D2 | Icône officielle | `logo/tete-serpent.png` reste le raster de marque ; `logo/tete-serpent.svg` est la source vectorielle officielle et `paseo-plugin/icon.svg` en est la copie | Paseo exige un SVG pour l'icône provider |
| D3 | Distribution 1.1 | GitHub Releases sur `github.com/GregoireLoens/harsnake` + archive `harsnake-<version>-<target>.tar.gz` + `SHA256SUMS` + `paseo-plugin/` | simple, vérifiable, sans infra supplémentaire |
| D4 | Installation | Script POSIX `scripts/install.sh`, sans `sudo`, sans Rust | vrai « clé en main » sur une machine vierge |
| D5 | Mise à jour | Commande intégrée `harsnake self-update` (et script wrapper), atomique + rollback | Paseo peut l'appeler via `installation.update` |
| D6 | Plugin Paseo | Inclus dans la release et installé **à la demande** via `--paseo` / `paseo plugin install <dir>` | pas de dépendance npm ni d'installation Paseo imposée |
| D7 | Migration | Le script d'installation retire l'ancien provider `agents.providers.harsnake` (avec backup) uniquement en mode `--paseo` | évite un provider en double et l'icône générique |
| D8 | README | **Anglais uniquement**, orienté tâches et vérifié par script | public open-source, utilisateur final |
| D9 | Canal | **Stable uniquement** en 1.1 ; pas de beta/nightly publié | simplicité, une seule matrice de test |
| D10 | Icône | `logo/tete-serpent.svg` est la source officielle ; `paseo-plugin/icon.svg` en est la copie | le SVG officiel est déjà fourni et respecte les contraintes Paseo |

---

## 4. Plugin provider Paseo

### 4.1 Pourquoi un plugin

Paseo affiche l'icône d'un provider à partir de l'enregistrement du provider. Un provider ACP déclaré dans `config.json` via `extends: "acp"` n'a pas de champ icône. Le plugin officiel permet :

- `icon: "icon.svg"` sur `runAcpProvider` ;
- une section **Installation** dans les réglages du provider (`inspect`, `checkForUpdates`, `update`) ;
- un `docsUrl` et un diagnostic ;
- une distribution versionnée avec le binaire.

### 4.2 Paquet

```text
paseo-plugin/
├── paseo-plugin.json
├── package.json
├── index.server.ts
├── icon.svg
└── assets/
    └── icon.png
```

`paseo-plugin.json` :

```json
{
  "id": "harsnake",
  "name": "Harsnake",
  "icon": "assets/icon.png",
  "media": [],
  "requirements": { "paseo": ">=0.18.2" }
}
```

`package.json` :

```json
{
  "name": "@gloens/paseo-harsnake",
  "private": true,
  "version": "1.1.0",
  "type": "module",
  "files": ["paseo-plugin.json", "index.server.ts", "icon.svg", "assets/"],
  "devDependencies": {
    "@getpaseo/plugin": "0.18.2",
    "typescript": "^5.9.3"
  },
  "scripts": { "typecheck": "tsc --noEmit" }
}
```

### 4.3 Enregistrement

```ts
// index.server.ts
import type { PluginServerContext } from "@getpaseo/plugin/server";
import { execCommand, spawnProcess, terminateProcess } from "@getpaseo/plugin/server";
import { runAcpProvider } from "@getpaseo/plugin/server/acp";

export default function contribute(server: PluginServerContext) {
  server.registerProvider({
    ...runAcpProvider({
      id: "harsnake",
      label: "Harsnake",
      icon: "icon.svg",
      command: ["harsnake", "acp"]
    }),
    docsUrl: "https://github.com/GregoireLoens/harsnake#paseo",
    installation: {
      installUrl: "https://github.com/GregoireLoens/harsnake#install",
      updateUrl: "https://github.com/GregoireLoens/harsnake#update",
      async inspect({ launch, signal }) {
        if (!launch?.resolved) return { status: "not_installed" };
        const { stdout } = await execCommand(
          launch.command,
          [...launch.args, "--version"],
          { env: launch.env, timeout: 20_000, signal }
        );
        return { status: "installed", version: stdout.trim().replace(/^harsnake\s+/, "") };
      },
      async checkForUpdates({ launch, signal }) {
        if (!launch) return { status: "unknown" };
        const { stdout } = await execCommand(
          launch.command,
          [...launch.args, "self-update", "--check", "--json"],
          { env: launch.env, timeout: 25_000, signal }
        );
        const result = JSON.parse(stdout) as {
          current: string;
          latest: string;
          update_available: boolean;
        };
        return result.update_available
          ? { status: "available", versions: [result.latest] }
          : { status: "current" };
      },
      async update({ launch, signal, report }) {
        if (!launch?.resolved) return { status: "failed", message: "harsnake is not installed" };
        const child = spawnProcess(
          launch.command,
          [...launch.args, "self-update", "--with-paseo", "--json"],
          { env: launch.env, stdio: "pipe" }
        );
        child.stdin.end();
        child.stdout.on("data", (chunk: Buffer) =>
          report({ type: "stdout", text: chunk.toString() })
        );
        child.stderr.on("data", (chunk: Buffer) =>
          report({ type: "stderr", text: chunk.toString() })
        );
        const stop = () => void terminateProcess(child);
        signal.addEventListener("abort", stop, { once: true });
        const code = await new Promise<number | null>((resolve, reject) => {
          child.once("error", reject);
          child.once("close", resolve);
        }).finally(() => signal.removeEventListener("abort", stop));
        return code === 0
          ? { status: "succeeded", message: "New sessions use the new version." }
          : { status: "failed", message: `self-update exited with code ${code}` };
      }
    }
  });
  return () => {};
}
```

Notes d'implémentation :

- `runAcpProvider` gère le process ACP, les sessions, les permissions, les updates et le replay.
- `execCommand`, `spawnProcess` et `terminateProcess` viennent de `@getpaseo/plugin/server`.
- `launch` contient la commande résolue et son environnement ; ne pas relancer `harsnake` depuis un PATH différent.
- `inspect` doit répondre en ≤ 20 s, `checkForUpdates` en ≤ 25 s.
- `update` n'a pas de timeout Paseo ; gérer l'abort et les processus enfants.

### 4.4 Icône

Exigences :

- **ICON-01** : `logo/tete-serpent.svg` est la source vectorielle officielle ; `paseo-plugin/icon.svg` est une copie de ce fichier (aucun raster embarqué, aucun lien externe).
- **ICON-02** : le SVG respecte les règles Paseo : racine `<svg>`, ≤ 64 Kio, pas de `<script>`, `<style>`, `<foreignObject>`, pas d'attribut `on*`, pas de `javascript:`, aucun `href` externe (hors `#...`).
- **ICON-03** : icône carrée (`viewBox="0 0 64 64"` ou équivalent), lisible sur fond clair et sombre, avec une marge interne.
- **ICON-04** : `paseo-plugin.json` utilise `assets/icon.png` (logo officiel) pour la fiche plugin ; le provider utilise `icon.svg`.
- **ICON-05** : un script `scripts/validate-icon.mjs` vérifie les règles ICON-02 sur `logo/tete-serpent.svg` et `paseo-plugin/icon.svg`, et échoue en CI.
- **ICON-06** : test visuel : le sélecteur de provider Paseo et l'onglet agent affichent le logo Harsnake, pas l'icône ACP générique.

### 4.5 Migration depuis le provider config

- **PLUG-01** : quand le plugin est installé, le provider `agents.providers.harsnake` de `~/.paseo/config.json` doit être supprimé (backup `.harsnake-backup-<timestamp>`), puis `paseo reload`.
- **PLUG-02** : si Paseo est absent, l'installation du plugin est ignorée avec un message ; le binaire et la config Harsnake restent installés.
- **PLUG-03** : si `pluginsEnabled` est faux, le script ne l'active pas. Il affiche le chemin exact : Settings → Plugins → Enable plugins, ou `pluginsEnabled: true` + `paseo reload`.
- **PLUG-04** : le plugin installé doit être `running` dans `paseo plugin ls` après installation.
- **PLUG-05** : une session Paseo créée via le plugin doit fonctionner comme en 1.0 (modèle, thinking, tools, skills, MCP injecté).
- **PLUG-06** : l'icône ne doit pas casser les clients Paseo plus anciens : `requirements.paseo >= 0.18.2`.

---

## 5. Installation clé en main

### 5.1 Artefacts de release

Chaque release GitHub `v1.1.0` publie :

```text
harsnake-1.1.0-x86_64-unknown-linux-gnu.tar.gz
harsnake-1.1.0-aarch64-unknown-linux-gnu.tar.gz
harsnake-1.1.0-x86_64-apple-darwin.tar.gz
harsnake-1.1.0-aarch64-apple-darwin.tar.gz
paseo-plugin-1.1.0.tar.gz
SHA256SUMS
```

Contenu du tarball binaire :

```text
harsnake
harsnake.toml.example
LICENSE
README.md
```

Contenu du tarball plugin :

```text
paseo-plugin.json
package.json
index.server.ts
icon.svg
assets/icon.png
```

- **REL-01** : les noms d'assets sont stables et documentés.
- **REL-02** : `SHA256SUMS` couvre tous les tarballs.
- **REL-03** : `harsnake --version` et `paseo-plugin.json` portent la même version.
- **REL-04** : la release contient les notes de version et le lien vers la spec.
- **REL-05** : les binaires Linux sont strippés ; le binaire macOS est signé/notarié si distribution publique.
- **REL-06** : un job CI `release-dry-run` construit les archives et vérifie les checksums avant tag.
- **REL-07** : la 1.1 ne publie que des releases **stables** (`v1.1.0`, pas de pré-release) ; le canal enregistré est `stable`.

### 5.2 `scripts/install.sh`

Usage :

```bash
curl -fsSL https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh | sh
```

Ou, recommandé :

```bash
curl -fsSL -o install.sh https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh
sh install.sh --version 1.1.0
```

- **INST-01** : détecte Linux/macOS et x86_64/aarch64 ; échoue clairement sur Windows/architecture inconnue.
- **INST-02** : télécharge l'archive et `SHA256SUMS` en HTTPS, vérifie le SHA-256 avant extraction.
- **INST-03** : installe le binaire dans `${HARSNAKE_INSTALL_DIR:-$HOME/.local/bin}` avec `chmod 755`, remplacement atomique.
- **INST-04** : installe la config dans `${XDG_CONFIG_HOME:-$HOME/.config}/harsnake/config.toml` si absente ; ne l'écrase jamais sans `--force`.
- **INST-05** : installe le plugin dans `${XDG_DATA_HOME:-$HOME/.local/share}/harsnake/paseo-plugin` et l'enregistre via `paseo plugin install` si Paseo est présent.
- **INST-06** : vérifie que `harsnake --version` fonctionne après installation et affiche la version installée.
- **INST-07** : si le répertoire d'installation n'est pas dans `PATH`, affiche la ligne `export PATH=...` sans modifier le shell rc.
- **INST-08** : écrit `~/.local/share/harsnake/install.json` (version, chemins, date, source, plugin installé ou non).
- **INST-09** : ne requiert jamais `sudo` ; en cas de permission refusée, propose `HARSNAKE_INSTALL_DIR`.
- **INST-10** : idempotent ; `--force` réinstalle, sinon une version déjà installée est conservée ou mise à jour explicitement.
- **INST-11** : options : `--version`, `--dir`, `--no-config`, `--paseo`, `--force`, `--dry-run`, `--quiet`, `--help`. Le canal est **stable uniquement** ; aucune option beta/nightly.
- **INST-12** : code de sortie 0 succès, 1 erreur, 2 usage, 3 téléchargement/checksum, 4 Paseo, 5 permission.

### 5.3 Paseo dans le script (à la demande)

- **INST-13** : **sans `--paseo`, le script n'installe pas le plugin Paseo**. Il installe uniquement le binaire et la config, puis affiche la commande manuelle.
- **INST-14** : `--paseo` active l'installation du plugin ; si Paseo est absent, afficher un message et continuer avec succès partiel (binaire installé), sans échouer.
- **INST-15** : si Paseo est présent mais `pluginsEnabled` faux, ne pas modifier la config ; afficher les instructions et continuer avec succès partiel.
- **INST-16** : sauvegarder `~/.paseo/config.json` avant la migration du provider config, et restaurer en cas d'échec du `paseo reload`.
- **INST-17** : après installation du plugin, exécuter `paseo plugin ls` et vérifier le statut `running` ; sinon afficher `paseo plugin logs harsnake`.
- **INST-18** : `install.json` enregistre `"channel": "stable"` et `"paseo_plugin": true|false`.

---

## 6. Mise à jour

### 6.1 Commande intégrée

```bash
harsnake self-update --check
harsnake self-update --check --json
harsnake self-update
harsnake self-update --with-paseo
harsnake self-update --rollback
```

- **UPD-01** : `--check` ne télécharge rien et retourne 0 si à jour, 10 si une mise à jour existe, 1 en erreur.
- **UPD-02** : `--check --json` produit un JSON stable :

```json
{
  "current": "1.0.0",
  "latest": "1.1.0",
  "channel": "stable",
  "update_available": true,
  "release_url": "https://github.com/GregoireLoens/harsnake/releases/tag/v1.1.0",
  "notes_url": "https://github.com/GregoireLoens/harsnake/releases/tag/v1.1.0",
  "asset": "harsnake-1.1.0-x86_64-unknown-linux-gnu.tar.gz"
}
```

- **UPD-03** : la mise à jour vérifie HTTPS, le SHA-256 de `SHA256SUMS` et la version de l'archive.
- **UPD-04** : téléchargement dans un fichier temporaire du même système de fichiers, puis `rename` atomique par-dessus le binaire.
- **UPD-05** : conserve l'ancien binaire en `harsnake.old` ; `--rollback` restaure la version précédente.
- **UPD-06** : ne touche jamais à la config, aux skills, aux workspaces ni aux fichiers projet.
- **UPD-07** : **sans `--with-paseo`, self-update ne touche pas au plugin Paseo**. Avec `--with-paseo`, met à jour le plugin installé (remove/reinstall local ou `paseo plugin update` si installé depuis une source suivie), puis `paseo reload`.
- **UPD-08** : si Paseo n'est pas présent ou si le plugin n'est pas installé, `--with-paseo` est un no-op avec message.
- **UPD-09** : après update, `harsnake --version` doit afficher la nouvelle version et `paseo plugin ls` doit rester `running`.
- **UPD-10** : `HARSNAKE_RELEASES_URL` permet un miroir privé ; l'URL GitHub est le défaut.
- **UPD-11** : pas de mise à jour si le binaire a été installé par un package manager non géré ; message explicite.
- **UPD-12** : le marqueur `install.json` est mis à jour après succès.
- **UPD-20** : `self-update` suit uniquement le canal **stable** en 1.1 ; `--check --json` inclut `"channel": "stable"` et refuse toute pré-release.

### 6.2 Paseo `installation`

Le plugin expose `inspect`, `checkForUpdates`, `update` et `status` :

- **UPD-13** : Paseo affiche la version installée dans les réglages du provider.
- **UPD-14** : Paseo affiche « Update available » quand `self-update --check --json` retourne `update_available: true`.
- **UPD-15** : le bouton **Update** exécute `harsnake self-update --with-paseo --json` et relaie stdout/stderr ; le canal reste stable.
- **UPD-16** : le `status` du provider inclut la version, le chemin de config (`HARSNAKE_CONFIG`) et la source d'installation.

### 6.3 Rollback

- **UPD-17** : `--rollback` restaure `harsnake.old`, vérifie `--version`, puis supprime le backup ou le conserve selon `--keep-backup`.
- **UPD-18** : en cas d'échec de checksum, d'extraction, de permission ou de remplacement, le binaire courant reste intact.
- **UPD-19** : test automatisé : update valide, update avec checksum corrompu, rollback.

---

## 7. README

### 7.1 Rôle

Le README est la page d'entrée du projet. Il doit permettre à un utilisateur qui ne connaît ni Rust ni ACP de :

1. installer Harsnake ;
2. le configurer avec une clé API ;
3. l'utiliser en CLI ;
4. l'installer dans Paseo avec le logo ;
5. le mettre à jour ;
6. diagnostiquer un problème simple.

### 7.2 Structure obligatoire

```text
1. Logo + tagline + badges
2. Ce que fait Harsnake (3–5 bullets)
3. Install (one-liner + manuel)
4. Quick start (config + première commande)
5. Paseo (plugin, icône, provider)
6. Update
7. Configuration (minimale + exemple)
8. CLI (table des commandes)
9. ACP
10. Skills
11. MCP
12. Architecture / performances
13. Sécurité
14. Troubleshooting
15. Développement / tests
16. Docs & specs
17. Licence
```

- **README-01** : logo officiel en haut, largeur raisonnable, lien vers `logo/tete-serpent.png`.
- **README-02** : badges CI, version, licence et ACP.
- **README-03** : commande d'installation copiable en une ligne + procédure manuelle.
- **README-04** : quickstart testé sur machine vierge, avec la config minimale et l'export de clé.
- **README-05** : section Paseo avec le plugin, l'icône, l'option `--paseo` et la commande manuelle `paseo plugin install`.
- **README-06** : section update avec `harsnake self-update` et `--check`.
- **README-07** : tableau CLI exact (`run`, `models`, `skills`, `self-update`, `acp`) et exit codes.
- **README-08** : exemple `AGENTS.md`, skills `.agents/skills`, MCP opt-in.
- **README-09** : avertissement sécurité auto-approbation + bash/MCP.
- **README-10** : troubleshooting : `harsnake not found`, clé API, Paseo plugin, icône, config, checksum.
- **README-11** : performances mesurées et machine de référence.
- **README-12** : aucun lien mort, aucune commande obsolète ; `scripts/check-readme.sh` vérifie les titres et liens locaux.
- **README-13** : version **anglaise uniquement** ; pas de `README.fr.md` en 1.1.

### 7.3 Contenu visuel

- Capture ou GIF du provider Harsnake avec son icône dans Paseo.
- Capture du CLI `harsnake run` (texte + tools) et/ou NDJSON.
- Pas de capture d'écran illisible sur mobile ; privilégier des blocs de commandes.
- Les images sont stockées dans `docs/assets/` et référencées avec des chemins relatifs.

### 7.4 Acceptance README

- **README-14** : un utilisateur peut installer + lancer un prompt en < 5 minutes.
- **README-15** : un utilisateur peut installer le plugin Paseo (avec `--paseo` ou la commande manuelle) et voir le logo sans lire la spec.
- **README-16** : `markdownlint` (ou script équivalent) et `scripts/check-readme.sh` passent en CI.

---

## 8. Tests et acceptance

### 8.1 Installation

| Scénario | Attendu |
|---|---|
| Machine propre Linux x86_64 | binaire, config, plugin, `harsnake --version` |
| `--dry-run` | aucune écriture, plan affiché |
| Checksum corrompu | échec code 3, aucun binaire partiel |
| Réinstallation même version | idempotente ; config conservée |
| Paseo absent | binaire + config installés, plugin ignoré proprement |
| Paseo présent, plugins désactivés | message clair, pas de modification de config Paseo |
| Ancien provider config | backup puis suppression, `paseo reload` OK |

### 8.2 Update

| Scénario | Attendu |
|---|---|
| 1.0 → 1.1 | version 1.1, config/skills intactes |
| `--check --json` | JSON stable, exit 0/10 |
| Checksum invalide | binaire courant intact |
| `--rollback` | version précédente restaurée |
| Paseo plugin | `paseo plugin ls` running après update |
| Icône | toujours visible après update |

### 8.3 Icône Paseo

- **TEST-ICON-01** : `node scripts/validate-icon.mjs` passe.
- **TEST-ICON-02** : installation du plugin dans un Paseo de test ; `paseo plugin ls` = running.
- **TEST-ICON-03** : capture du sélecteur de provider et de l'onglet agent avec le logo.
- **TEST-ICON-04** : le provider reste fonctionnel (prompt, modèle, thinking, tools).

### 8.4 README

- **TEST-README-01** : `scripts/check-readme.sh` vérifie les sections obligatoires.
- **TEST-README-02** : tous les liens internes existent.
- **TEST-README-03** : quickstart rejoué dans un conteneur propre (sans Rust) si le binaire de release est disponible.
- **TEST-README-04** : captures à jour avec la version 1.1.

### 8.5 Non-régression 1.0

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Tests Paseo 1.0 rejoués : provider, modèle/thinking, auto-approve, skills, MCP, compaction, cancel.
- Performance : release ≤ 15 Mio, démarrage `--version` ≤ 30 ms p95, RSS ACP ≤ 30 Mio.

---

## 9. Jalons

| Jalon | Contenu | Critère |
|---|---|---|
| M1 — Plugin + icône | plugin Paseo, `icon.svg`, `runAcpProvider`, migration config | logo visible dans Paseo, prompt fonctionnel |
| M2 — Packaging | release tarballs, checksums, `install.sh`, config/plugin | installation propre Linux x86_64 |
| M3 — Update | `harsnake self-update`, `--check --json`, rollback, callbacks Paseo | update 1.0 → 1.1 + rollback |
| M4 — README + release | README, captures, CI packaging, tests non-régression | `v1.1.0` publiée |

---

## 10. Risques

| Risque | Impact | Mitigation |
|---|---|---|
| API plugin Paseo instable | icône/provider cassé | épingler `@getpaseo/plugin` 0.18.2, test réel, requirements Paseo |
| SVG refusé par Paseo | icône générique | validateur local + installation dans Paseo de test |
| Script d'install interrompu | binaire partiel | extraction temp + checksum + rename atomique |
| Self-update compromis | exécution de code | HTTPS, SHA-256, pas de sudo, release notes, rollback |
| Conflit provider config/plugin | provider en double | migration avec backup + `paseo reload` |
| Paseo plugins désactivés | plugin non visible | diagnostic explicite, pas d'activation silencieuse |
| README qui dérive | mauvais onboarding | check-readme + quickstart CI + revue release |
| macOS non testé | install cassée | job CI/matrice macOS ou test manuel avant release |

---

## 11. Décisions finalisées

- **Canal** : `stable` uniquement ; pas de beta/nightly en 1.1.
- **Icône** : `logo/tete-serpent.svg` fourni par l'utilisateur, copié en `paseo-plugin/icon.svg`.
- **Plugin Paseo** : inclus dans la release, installé **à la demande** (`--paseo`).
- **README** : anglais uniquement.
- **Distribution** : GitHub Releases + répertoire local pour le plugin (pas de npm en 1.1).

- **Dépôt/release URL** : `github.com/GregoireLoens/harsnake`, installation via `https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh`.
- **Aucune question ouverte.**

---

## 12. Annexes

### A. Sortie `self-update --check --json`

Voir UPD-02.

### B. Arborescence release

```text
release/
├── harsnake-1.1.0-x86_64-unknown-linux-gnu.tar.gz
├── harsnake-1.1.0-aarch64-unknown-linux-gnu.tar.gz
├── harsnake-1.1.0-x86_64-apple-darwin.tar.gz
├── harsnake-1.1.0-aarch64-apple-darwin.tar.gz
├── paseo-plugin-1.1.0.tar.gz
└── SHA256SUMS
```

### C. `install.json` (marqueur)

```json
{
  "version": "1.1.0",
  "channel": "stable",
  "installed_at": "2026-12-12T17:00:00Z",
  "install_dir": "/home/me/.local/bin",
  "config_path": "/home/me/.config/harsnake/config.toml",
  "plugin_dir": "/home/me/.local/share/harsnake/paseo-plugin",
  "paseo_plugin": true,
  "source": "github:GregoireLoens/harsnake"
}
```

### D. Définition du README « bon »

Un bon README 1.1 :

- tient en **une page** pour le quickstart ;
- montre le logo et une capture Paseo réelle ;
- ne demande pas de lire la spec pour installer ;
- donne la commande exacte pour chaque étape ;
- explique la mise à jour et le rollback ;
- prévient des risques de l'auto-approbation ;
- reste vrai à chaque release grâce aux scripts de vérification.
