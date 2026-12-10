# 16 — Tests

## 1. Objectif

Prouver que Harsnake :

- parle ACP correctement ;
- survit aux crashs ;
- respecte les budgets de tokens ;
- ne casse pas la sécurité ;
- fonctionne avec des modèles open source réels et simulés.

## 2. Pyramide

```text
        e2e Paseo/ACP
      intégration process
    tests de composants
  tests unitaires (Effect)
```

## 3. Tests unitaires

### Modules

- `config/` : parsing, précédence, fusion, erreurs ;
- `acp/` : conversion content blocks, erreurs, mapping ;
- `agent/` : budgets, sélection d'historique, compaction ;
- `tools/` : chaque outil, chemins, troncature ;
- `providers/` : parsing SSE, tool calls, erreurs ;
- `store/` : migrations, transactions, requêtes ;
- `mcp/` : lifecycle, découverte, appels.

### Frameworks

- `bun test` ;
- Effect `TestContext` pour les services ;
- `fast-check` pour les propriétés ;
- snapshots pour les prompts.

## 4. Tests d'intégration

### 4.1 Fake ACP client

Un client en mémoire qui :

- envoie `initialize` ;
- crée une session ;
- envoie un prompt ;
- collecte les `session/update` ;
- répond aux permissions ;
- annule.

Permet de tester l'ACP sans Paseo.

### 4.2 Fake provider

Un serveur HTTP local qui :

- répond en SSE ;
- simule des tool calls ;
- simule des erreurs (429, 500, timeout, stream coupé) ;
- renvoie un usage ;
- peut être scripté.

### 4.3 Fake MCP

| serveur MCP factice ;
- serveur HTTP factice ;
- terminal ACP factice (`terminal/create`, `output`, `wait_for_exit`, `kill`, `release`) ;
- FS local factice ;
- outil qui renvoie du texte, du JSON, une erreur, un gros résultat.

### 4.4 Base

- `:memory:` pour les unités ;
- fichier temporaire pour les migrations et la reprise ;
- `kill -9` simulé par un arrêt brutal du process.

## 5. Tests de scénarios

| Scénario | Attendu |
| --- | --- |
| prompt simple | texte streamé, `end_turn` |
| outil `read` | tool_call + résultat |
| outil `edit` + permission | demande, acceptation, diff |
| permission refusée | tool error, turn continue |
| annulation | `cancelled` |
| crash en step | reprise |
| crash après admission | prompt non perdu |
| compaction | résumé, historique réduit |
| fork | session indépendante |
| load | historique rejoué |
| MCP 50 outils | index court, `mcp.call` |
| shell via terminal ACP | `terminal/create` + `wait_for_exit` + `output` + `release` |
| shell timeout | `terminal/kill` + `output` + `release` |
| shell annulé | `terminal/kill` + `release` |
| client sans terminal | fallback `Bun.spawn` |
| provider 429 | retry |
| provider stream coupé | retry ou erreur |
| contexte trop grand | compaction |
| client lent | backpressure |
| stdout fermé | arrêt propre |

## 6. Tests de tokens

### 6.1 Budgets

- system < 800 ;
- tools < 1 500 ;
- sortie d'outil < 6 000 caractères ;
- ledger cohérent.

### 6.2 Snapshots

- un prompt de 10k tokens produit un ledger attendu ;
- 50 outils MCP n'ajoutent pas 10k tokens ;
- une compaction réduit l'historique de 40 % ;
- le cache hit est mesuré.

### 6.3 Property tests

- pour toute taille de sortie, le prompt final ≤ budget ;
- pour tout chemin, la résolution reste dans la racine ou exige une permission ;
- pour tout message, le replay produit le même état.

## 7. Tests de crash

### 7.1 Kill -9

1. lancer un turn avec un outil lent ;
2. `kill -9` ;
3. relancer ;
4. vérifier :
   - la session existe ;
   - le claim est repris ;
   - l'outil non idempotent n'est pas rejoué ;
   - le message est marqué interrompu.

### 7.2 Crash SQLite

- couper l'écriture au milieu d'une transaction ;
- vérifier l'intégrité ;
- vérifier la reprise.

### 7.3 Crash provider

- couper le stream ;
- vérifier le retry ;
- vérifier l'absence de doublon.

## 8. Tests de sécurité

- chemin `../../etc/passwd` ;
- symlink hors racine ;
- `*.env` ;
- `sudo` ;
- commande destructive ;
- secret dans un fichier ;
- MCP qui renvoie une injection ;
- tool output de 1 Mo ;
- header MCP secret ;
- log redaction.

## 9. Tests ACP

### 9.1 Conformité

- JSON-RPC valide ;
- ids ;
- erreurs ;
- notifications ordonnées ;
- stdout pur.

### 9.2 Compatibilité Paseo

- lancer Paseo contre Harsnake ;
- session/new, prompt, permission, cancel, load ;
- vérifier l'affichage des tool calls ;
- vérifier les images ;
- vérifier le fork.

### 9.3 Fuzz

- messages JSON malformés ;
- champs manquants ;
- tailles extrêmes ;
- ids inconnus ;
- méthodes inconnues.

## 10. Tests de performance

| Test | Cible |
| --- | --- |
| démarrage | < 300 ms |
| initialize | < 100 ms |
| session/new | < 500 ms |
| overhead par step | < 50 ms |
| mémoire | < 150 Mo |
| 100 sessions | pas d'explosion |
| 1 Mo tool output | pas de blocage |

## 11. Golden tests

- prompts système ;
- prompts de compaction ;
- transcript d'un turn simple ;
- transcript d'un tool call ;
- ledger ;
- erreurs ACP.

Les goldens sont versionnés et mis à jour explicitement.

## 12. CI

### Jobs

1. lint + typecheck ;
2. unités ;
3. intégration fake provider/ACP/MCP ;
4. crash/reprise ;
5. tokens ;
6. sécurité ;
7. e2e Paseo (si disponible) ;
8. build binaire.

### Règles

- pas de réseau en CI sauf tests `live` marqués ;
- pas de credentials utilisateur ;
- HOME temporaire ;
- base temporaire ;
- timeouts stricts.

## 13. Couverture

- cible : 70 % sur `agent`, `tools`, `store`, `acp` ;
- pas d'objectif global ;
- les chemins critiques (admission, claim, compaction, permissions) doivent être couverts.

## 14. Tests manuels

### Checklist Paseo

- [ ] prompt texte
- [ ] image
- [ ] `@fichier`
- [ ] read
- [ ] edit + permission
- [ ] refus
- [ ] shell long + cancel
- [ ] load
- [ ] fork
- [ ] MCP stdio
- [ ] MCP HTTP
- [ ] modèle local
- [ ] modèle cloud
- [ ] crash + reprise

### Checklist CLI

- [ ] `--version`
- [ ] `--config`
- [ ] `--log-level`
- [ ] stdin EOF
- [ ] SIGTERM

## 15. Critères d'acceptation

1. Tous les scénarios critiques passent.
2. Un crash ne perd pas de prompt.
3. Un outil non idempotent n'est pas rejoué.
4. Les budgets sont testés.
5. Les secrets ne fuitent pas.
6. ACP est conforme.
7. Paseo fonctionne.
8. La CI est verte.
9. Les goldens sont à jour.
10. Un test qui échoue indique le code d'erreur.
