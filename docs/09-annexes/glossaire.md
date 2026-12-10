# Glossaire

| Terme | Définition |
| --- | --- |
| **ACP** | Agent Client Protocol, protocole NDJSON utilisé par `opencode acp` pour piloter OpenCode depuis un éditeur. |
| **Agent** | Configuration nommée (modèle, prompt, permissions, mode) qui définit un comportement. |
| **Aggregate** | Flux ordonné d'événements durables, identifié par un `aggregateID` (souvent une session). |
| **Blob** | Contenu binaire content-addressed (SHA-256), référencé par des sessions, médias ou artefacts. |
| **Bus** | Service de publication d'événements durables/éphémères, avec projections et journal. |
| **Claim** | Marqueur durable d'une exécution en cours (`time_suspended`), utilisé pour la reprise après crash. |
| **Code Mode** | Exécution d'un programme (JavaScript/Bun) qui appelle des outils, au lieu d'appels outil par outil. |
| **Compaction** | Résumé structuré de l'historique pour tenir dans la fenêtre du modèle. |
| **Doorbell** | Mécanisme qui réveille ou prolonge un drain d'exécution. |
| **Drain** | Un turn d'exécution : boucle de steps jusqu'à ce que la session reste idle. |
| **Durable event** | Événement persisté, ordonné par agrégat, rejouable. |
| **Environment** | Plan d'exécution (local, machine, workspace, mémoire) où vivent fichiers et processus. |
| **Éphémère** | Événement non persisté, non rejouable (statut, deltas, notifications). |
| **Fork** | Copie d'une session jusqu'à un point de divergence. |
| **GUI plugin** | Extension d'interface (commandes, panneaux, slots, thèmes) chargée dans l'app/desktop. |
| **Hook** | Point d'extension d'un plugin (session, tool, permission, push, shell, aisdk). |
| **Inbox** | File durable des prompts/travaux admis mais pas encore projetés. |
| **Instance** | Graphe de services compilé pour une Location. |
| **Job** | Tâche durable (shell, subagent, image, vidéo, Code Mode) avec reprise et annulation. |
| **Location** | Répertoire de travail (avec workspace optionnel) auquel une Instance est associée. |
| **MCP** | Model Context Protocol : serveurs d'outils/ressources/prompts. |
| **Model.Ref** | Référence `provider/model` ou `provider/model#variant`. |
| **Party** | Sous-système d'exécution : Core, Server, Client, TUI, App… |
| **Permission** | Autorisation demandée à l'utilisateur pour une action (read, edit, shell…). |
| **Policy** | Règle déclarative d'accès à une ressource (`provider.use`, `mcp.use`…). |
| **Projection** | Écriture SQLite dérivée d'un événement, dans la même transaction. |
| **Prompt** | Entrée utilisateur (texte, fichiers, agents, skills) admise dans l'inbox. |
| **Provider** | Service d'un modèle (OpenAI, Anthropic, Bedrock…). |
| **PTY** | Pseudo-terminal. Simple (meurt avec le serveur) ou persistant (démon). |
| **Revert** | Annulation durable d'un tour : capture, puis restauration des fichiers et de l'historique. |
| **Runner** | Composant qui exécute un turn : steps, outils, retries, compaction. |
| **Session** | Unité de conversation durable. |
| **Skill** | Paquet d'instructions activable (`SKILL.md`). |
| **Snapshot** | Capture content-addressed de l'état des fichiers pour diff/revert. |
| **SSE** | Server-Sent Events, flux `/api/event`. |
| **Step** | Un appel modèle unique, avec ses outils. |
| **Subagent** | Session enfant créée par l'outil `subagent`. |
| **Tool** | Capacité exécutable exposée au modèle. |
| **Turn** | Ensemble des steps d'un prompt jusqu'à l'inactivité. |
| **VCS** | Git/Mercurial : statut, branches, diffs. |
| **Worktree** | Checkout Git séparé, rattaché à un projet. |
| **Workspace** | Environnement connecté (local, machine, cloud) pour un projet. |
