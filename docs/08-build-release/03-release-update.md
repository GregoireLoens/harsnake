# Release, mise à jour et distribution

## 1. Canaux

`plan-release.sh` décide du canal à partir de l'événement, de la ref et des inputs :

| Déclencheur | Canal | Version | npm tag | CLI | Desktop | Node | Release |
| --- | --- | --- | --- | --- | --- | --- | --- |
| schedule/dispatch sur `dev` | `dev` | `0.0.0-dev-<run>` | `dev` | oui | oui | oui | non |
| dispatch sur `dev` avec bump/version | `latest` | `x.y.z` | `latest` | oui | oui | non | oui |
| push/dispatch sur `beta` | `beta` | `0.0.0-beta-<run>` | — | non | oui | non | non |
| pull request | `pr` | `0.0.0-pr-<run>` | `pr` | oui | oui | oui | oui (dry run) |

- un release **stable** exige des release notes et un acteur autorisé (liste de releasers) ;
- une version stable ne peut pas être republiée ;
- la version majeure minimale est 2.0.0 ;
- `script/release.ts` génère les notes, ouvre l'éditeur, demande confirmation et déclenche `release.yml`.

## 2. Gate de qualité

Pour `latest` :

1. `verify` réutilise `check-test.yml` (build Linux/Windows, tests unitaires, e2e) ;
2. le tag n'est poussé qu'après succès ;
3. les jobs de build n'ont **aucun secret** ;
4. les jobs de signature/publication check-out uniquement `.github/release/` et traitent les artefacts comme des données ;
5. les secrets viennent d'AWS Secrets Manager via OIDC ;
6. les tokens R2 sont éphémères (30 min).

`.github/release/` et `release.yml` sont la frontière de sécurité des releases.

## 3. Build et signature

- builds séparés de la signature ;
- artefacts vérifiés (`verify-artifacts.sh`) ;
- signatures macOS (`sign-cli-macos.sh`, `sign-desktop-macos.sh`, `sign-native-macos.sh`) ;
- vérification des signatures Windows (`verify-signatures-windows.sh`) ;
- checksums (`write-checksums.sh`) ;
- blockmaps pour les mises à jour différentielles.

## 4. Publication

| Cible | Script |
| --- | --- |
| npm | `publish-npm.sh` |
| GitHub Release | `publish-github-release.sh` |
| CLI (R2) | `publish-cli.sh` |
| Desktop (R2) | `publish-desktop.sh` |
| Node | `publish-native.sh` |
| Homebrew | `render-homebrew.sh`, `publish-homebrew.sh` |
| AUR | `render-aur.sh`, `publish-aur.sh` |
| Winget | `render-winget.sh` |
| Docker | `publish-docker.sh` |
| Discord | `publish-discord.sh` |
| process-daemon | `publish-process-daemon.sh` |
| site | `deploy-site.sh` |
| données | `deploy-data.sh` |

Les versions des `package.json` sont alignées sur la version de release avant `pack`.

## 5. Packaging npm

`script/pack.ts` :

1. nettoie `dist/npm` et `dist/archives` ;
2. réécrit toutes les versions des `package.json` en workspace ;
3. `bun install` ;
4. `bun run pack` pour : `schema`, `codemode`, `theme`, `ai`, `util`, `protocol`, `client`, `plugin`, `plugin-browser`, `core`, `simulation`, `server`, `sdk`, `ui`, `cli`.

Les sorties vont dans `dist/npm` et `dist/archives`.

## 6. Mises à jour

`packages/cli/src/services/updater.ts` :

- vérifie `https://opencode.ai/update/api/<channel>/<artifact>/<distribution>?current=<version>` ;
- gère les méthodes `curl`, `npm`, `pnpm`, `bun`, `yarn`, `vp`, `brew`, `winget` ;
- détecte le propriétaire de l'installation (npm global, Volta, mise, etc.) et refuse de mettre à jour une copie gérée par un autre outil ;
- télécharge, vérifie, remplace ;
- publie `InstallationEvent.UpdateAvailable`/`Updated` ;
- `autoupdate`/`update` contrôle la politique (`disable`, `notify`, `auto`).

### Desktop

`electron-updater` :

- feeds séparés par canal (dev, beta, prod) ;
- notification, téléchargement, installation au redémarrage ;
- blockmaps pour les delta.

### Service local

La CLI compare la version du service à la sienne. En cas de mismatch :

- avertit ;
- ou remplace le service selon la politique ;
- ne réutilise pas un serveur incompatible.

## 7. CLI Rust et démon

Workflows dédiés :

- `release-cli-rs.yml` : publie une préversion `cli-rs-v<version>` (jamais « Latest ») ;
- `release-process-daemon.yml` : publie `opencode-pty` ;
- `check-cli-rs.yml` et `check-process-daemon.yml` vérifient la parité/le build.

## 8. Canaux de version

| Canal | Usage |
| --- | --- |
| `local` | build local, flags expérimentaux activés |
| `dev` | nightly/dev, npm `dev`, desktop |
| `beta` | équipe, desktop uniquement |
| `latest` | stable, npm `latest` |
| `next` | préversion ponctuelle |
| `pr` | build de PR, dry run |

Les canaux influencent :

- le répertoire de données/état ;
- les flags par défaut ;
- les feeds de mise à jour ;
- le port du service (`0xC0DE` pour les canaux standards).

## 9. Numérotation

- stable : `x.y.z` ;
- dev/beta/pr : `0.0.0-<canal>-<run>[.<attempt>]` ;
- CLI Rust : `cli-rs-v<version>` ;
- daemon : `0.6.0` (indépendant).

## 10. Sécurité de la chaîne

1. Versions exactes et `minimumReleaseAge` (3 jours).
2. Build sans secrets.
3. Signature vérifiée avant publication.
4. Checksums publiés.
5. Tokens éphémères.
6. Releases stables réservées aux releasers.
7. Gate de tests avant tag.
8. Les artefacts sont traités comme des données par les jobs de publication.

## 11. Rollback

- unpublish npm possible sous 72 h (mais à éviter) ;
- retirer un tag GitHub et republier une version corrigée ;
- desktop : garder l'ancien feed tant que le nouveau n'est pas validé ;
- service : `opencode service restart` après downgrade ;
- base : une migration ne se downgrade pas ; sauvegarder avant.

## 12. Fichiers de référence

- `.github/release/plan-release.sh`, `publish-*.sh`, `sign-*.sh`, `verify-*.sh`.
- `.github/workflows/release.yml`, `nightly-beta.yml`, `release-cli-rs.yml`, `release-process-daemon.yml`.
- `script/release.ts`, `script/pack.ts`.
- `packages/cli/src/services/updater.ts`, `version.ts`.
- `packages/desktop/electron-builder.config.ts`.
