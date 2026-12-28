# iWillDoIt — architecture et décisions techniques

## Vue d'ensemble

```
crates/
  taskflow-core   Logique métier, SQLite, stockage des fichiers, sauvegardes, partage (bibliothèque)
  taskflow-mcp    Serveur MCP STDIO pour Claude Code (exécutable iwilldoit-mcp.exe, sans interface)
  taskflow-app    Application de bureau Slint (exécutable iWillDoIt.exe) + intégrations Windows
```

L'interface et le serveur MCP n'exécutent **aucune requête SQL** : tout passe par
`taskflow_core::Store`, qui valide, écrit dans une transaction, journalise l'historique
et met à jour l'index de recherche.

| Module demandé   | Emplacement                                          |
|------------------|------------------------------------------------------|
| Core             | `taskflow-core/src/store/*`, `model.rs`              |
| Database         | `taskflow-core/src/db` (ouverture, PRAGMA, migrations) |
| Storage          | `taskflow-core/src/storage.rs`                       |
| Backup           | `taskflow-core/src/backup.rs`                        |
| Partage          | `taskflow-core/src/share.rs`                         |
| MCP              | `taskflow-mcp`                                       |
| UI               | `taskflow-app/ui/*.slint`, `taskflow-app/src/ui/*`   |
| Notifications    | `taskflow-app/src/platform/notify.rs`                |
| Platform         | `taskflow-app/src/platform/*` (raccourcis, instance unique, presse-papiers, démarrage auto) |

## Choix techniques

- **Rust + Slint** (rendu logiciel, backend winit) : pas de navigateur embarqué, pas de
  contexte OpenGL → mémoire minimale. Licence Slint « Royalty-free Desktop » (attribution
  dans « À propos »).
- **SQLite** (rusqlite, `bundled`) : WAL, `synchronous=FULL` (aucune perte en cas de
  coupure), clés étrangères, index partiels sur les tâches non supprimées, FTS5
  sans contenu dupliqué (`content=''`) pour la recherche globale, requêtes préparées
  mises en cache.
- **Migrations** : fichiers SQL numérotés, version dans `PRAGMA user_version`, chaque
  migration dans sa transaction. Une base plus récente que l'application est refusée.
- **Pièces jointes** : fichiers dans `attachments/` sous un nom interne `<uuid>.<ext>`
  (jamais le nom fourni), écriture atomique (`.part` puis renommage), SHA-256 (doublons
  sur une même tâche détectés), miniatures PNG 320 px dans `thumbs/` générées à l'ajout
  et régénérées si absentes. Les originaux ne sont jamais modifiés.
- **Concurrence interface / MCP** : deux processus partagent la base en WAL ; transactions
  `IMMEDIATE` + `busy_timeout` 10 s. L'interface surveille `PRAGMA data_version`
  (requête de quelques microsecondes toutes les 2 s) pour se rafraîchir quand Claude
  Code modifie les données.
- **Historique** : écrit dans la même transaction que la modification (origine `user`,
  `claude` avec le nom de l'outil, ou `system`). Les valeurs sont tronquées à 500 caractères.
- **Corbeille** : suppression logique (`deleted_at`), restauration, suppression définitive
  distincte qui efface aussi les fichiers.
- **Sauvegardes** : `VACUUM INTO` (instantané cohérent même pendant l'écriture) + pièces
  jointes dans un ZIP avec manifeste ; verrou fichier contre les sauvegardes simultanées ;
  vérification `integrity_check` ; restauration précédée d'une sauvegarde de sécurité.

## Données

Dossier par défaut : `%APPDATA%\iWillDoIt` (`taskflow.db`, `attachments/`, `thumbs/`,
`backups/`). Priorité : variable `TASKFLOW_HOME`, puis mode portable (`portable.flag`
à côté de l'exécutable → `.\data`), puis dossier choisi dans les paramètres
(`location.txt`), puis le dossier par défaut.

## Sécurité MCP

- Transport STDIO uniquement : aucun port ouvert.
- Réglages relus **à chaque appel** : activation, lecture seule / lecture-écriture,
  actions destructrices. Révoquer l'accès dans l'interface prend effet immédiatement.
- Les outils d'écriture passent par les mêmes services que l'interface (validation,
  historique). `delete_task` exige l'autorisation des actions destructrices **et**
  `confirm=true`, et ne fait que placer la tâche dans la corbeille.
- Aucun chemin de fichier n'est accepté en entrée : les pièces jointes sont lues par
  identifiant, ajoutées par contenu (base64 ou texte).
- Chaque appel est journalisé (outil, tâche, date, résultat, origine Claude) sans le
  contenu des arguments.
