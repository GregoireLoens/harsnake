# Compaction du contexte

## 1. Problème

Un agent de codage produit un historique qui dépasse vite la fenêtre du modèle : lectures de fichiers, sorties d'outils, raisonnements, résultats de sous-agents. OpenCode ne se contente pas de tronquer : il **résume** l'historique en un checkpoint structuré, conserve une queue récente verbatim et réécrit la projection.

## 2. Configuration

`ConfigCompaction.Info` (`packages/schema/src/config/compaction.ts`) :

| Champ | Type | Effet |
| --- | --- | --- |
| `auto` | bool | active la compaction automatique |
| `background` | bool | écrit le résumé en arrière-plan à l'approche du seuil (défaut `true`) |
| `keep.tokens` | int | tokens de conversation récente conservés verbatim |
| `buffer` | pourcentage ou tokens | marge libre sous la fenêtre avant compaction (`"20%"` = compacter à 80 %) |

Le pourcentage accepte `1%` à `99%` (décimales permises).

## 3. Fenêtre et réserves

`packages/core/src/session/compaction.ts` :

- `UNKNOWN_WINDOW = 200_000` : fenêtre supposée quand le modèle n'en déclare pas ;
- `RESERVE_MIN = 16_000` : minimum libre pour la dernière réponse et le résumé ;
- `RESERVE_SHARE = 0.15` : réserve proportionnelle à la fenêtre ;
- `SUMMARY_OUTPUT_FLOOR = 32_000` : sortie minimale allouée au résumé ;
- `SHRINK_STEPS = [0.85, 0.7, 0.5, 0.35]` : réductions successives de la transcription envoyée au summarizer ;
- `PRECOMPUTE_LEAD = 60_000` : tokens avant le plafond où un résumé d'arrière-plan démarre ;
- `CACHE_LIFETIME = 5 * 60_000` et `CACHE_MARGIN = 30_000` : un résumé d'arrière-plan ne démarre que s'il reste assez de lifetime au cache de la dernière réponse ;
- `PRECOMPUTED_TAIL_SHARE = 0.4` : part maximale de la queue conservée à côté d'un résumé précalculé ;
- `PRECOMPUTE_MAX_FAILURES = 2` : au-delà, la précompaction est abandonnée ;
- `IMAGE_TOKEN_ESTIMATE = 1_500`, `PDF_TOKEN_ESTIMATE = 2_000` : estimations pour les médias.

## 4. Déclenchement

La compaction peut être :

1. **automatique** : à chaque frontière de step, `context-usage` estime l'occupation ; si elle dépasse le seuil (`fenêtre - buffer - réserve`), une barrière de compaction est insérée ;
2. **demandée** : `Session.compact` admet un élément `compaction` dans l'inbox ;
3. **précalculée** : quand `background` est actif, un résumé est écrit avant le seuil, puis « swappé » quand la compaction devient nécessaire.

Une compaction est une **barrière** : elle s'exécute à un point d'insertion sûr, jamais au milieu d'un stream.

## 5. Algorithme

1. **Sélection** : messages à résumer (tout avant `keepID`) et queue à conserver verbatim (`keep.tokens`).
2. **Transcription** : les échanges sont aplatis en transcript, avec des niveaux de réduction successifs :
   - `0` : complet ;
   - `OUTPUTS_CLIPPED` : sorties d'outils coupées (`TRANSCRIPT_CLIP = 2_000` caractères) ;
   - `OUTPUTS_REMOVED` : sorties supprimées ;
   - `USER_ONLY` : seuls les messages utilisateur ;
   - `OMITTED` : échanges omis.
   Les niveaux sont appliqués dans cet ordre jusqu'à tenir dans la fenêtre du summarizer.
3. **Prompt** : `buildPrompt(update, legacy, jobs)` produit un prompt qui exige un format structuré et interdit les préambules. En mode `update`, il met à jour un checkpoint existant au lieu de repartir de zéro.
4. **Appel modèle** : le résumé est généré par un modèle (celui de la session ou un modèle dédié), avec un budget de sortie garanti.
5. **Validation** : le texte doit remplir le template ; sinon, un `NUDGE` demande de recommencer sans outils.
6. **Écriture** : le résumé devient un message de compaction ; les messages résumés sont marqués comme remplacés ; la queue reste visible.
7. **Événements** : `session.compaction.started`, `delta` (si streaming), `ended` ou `failed`.

## 6. Template de résumé

Le template impose des sections (selon le mode) :

- **Objective** : ce que l'utilisateur veut ;
- **Decisions** : choix actés et leurs raisons ;
- **Work State** : fait / en cours / bloqué ;
- **Next Move** : prochaine action concrète ;
- **Relevant Files** : chemins exacts ;
- **Important Context** : invariants, contraintes, pièges.

Règles clés :

- préserver les chemins, symboles, commandes, erreurs et identifiants **exactement** ;
- ne pas répéter les instructions du dépôt (`AGENTS.md`) ni l'environnement : ils seront réinjectés ;
- ne pas mentionner le processus de compaction ;
- reporter les questions utilisateur non résolues ;
- conserver l'état du workflow (modifications non commitées, commit, push, review, merge) ;
- les informations récentes priment sur le checkpoint précédent.

## 7. Résumé d'arrière-plan

Quand `background: true` :

- à `PRECOMPUTE_LEAD` tokens du plafond, un résumé est lancé en arrière-plan ;
- il ne streame pas de deltas et facture dans l'usage de la session ;
- il est conservé jusqu'à ce que la compaction automatique soit due ;
- s'il reste moins de `CACHE_MARGIN` de lifetime au cache, il n'est pas lancé (le coût serait inutile) ;
- un résumé tenu mais dont la queue a trop grandi est remplacé ou recalculé (`PRECOMPUTED_TAIL_SHARE`) ;
- après `PRECOMPUTE_MAX_FAILURES`, la précompaction est désactivée pour la session.

Un résumé précalculé mais jamais utilisé coûte quand même des tokens : c'est un compromis assumé pour éviter une pause de 30–60 s au moment critique.

## 8. Contexte et médias

`context-usage.ts` estime :

- tokens de texte (approximation par caractères) ;
- images (`1_500` tokens) et PDF (`2_000`) ;
- sorties d'outils volumineuses ;
- instructions et skills.

`media-limit.ts` et `MAX_MEDIA_RECOVERIES = 4` gèrent les médias trop gros : réduction, remplacement par référence, ou erreur explicite.

## 9. Compaction des sous-agents

`compaction-subagents.ts` : les résultats de sous-agents peuvent être volumineux. Ils sont :

- résumés séparément ;
- rattachés au message parent comme résultat synthétique ;
- exclus de la transcription si déjà résumés.

## 10. Échecs

- **Summarizer en erreur** : `session.compaction.failed`, l'historique d'origine est conservé ; le turn peut continuer ou échouer selon la politique.
- **Conflit** : deux compactions simultanées sont sérialisées (`CompactionConflictError`).
- **Session busy** : `Session.compact` peut être refusé si une compaction est déjà en cours.
- **Contexte encore trop grand** : les niveaux de transcript sont appliqués jusqu'à `OMITTED` ; si cela ne suffit pas, l'erreur est remontée.

## 11. Interaction avec revert et fork

- Un revert prépare une capture avant compaction ; la compaction ne doit pas rendre un revert impossible.
- Un fork copie l'historique **projeté** (compaction incluse) ; le checkpoint est un message comme un autre.
- Un import de session peut contenir un checkpoint d'une version antérieure : `legacy` déclenche une réécriture au format courant.

## 12. Invariants

1. Une compaction ne s'exécute jamais au milieu d'un stream.
2. Le résumé ne remplace jamais les messages récents (`keep`).
3. Les instructions et l'environnement ne sont pas résumés : ils sont réinjectés.
4. Un échec de compaction ne détruit pas l'historique.
5. Le coût du résumé est imputé à la session.
6. Un résumé précalculé n'est utilisé que s'il correspond au modèle et à la fenêtre courants (stamp).
