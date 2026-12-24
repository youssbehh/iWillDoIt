# Connecter TaskFlow à Claude Code (MCP)

TaskFlow fournit un serveur MCP local, `taskflow-mcp.exe`, installé à côté de
`TaskFlow.exe`. Il communique avec Claude Code par l'entrée/sortie standard
(STDIO) : **aucun port réseau n'est ouvert**. Il fonctionne même si l'interface
de TaskFlow est fermée.

## 1. Autoriser l'accès dans TaskFlow

Paramètres → Intégrations → Claude Code :

- **Activer l'accès** : tant qu'il est désactivé, chaque appel est refusé.
- **Permission** : *Lecture seule* (consulter tâches, clients, projets, historiques,
  images, pièces jointes, recherche) ou *Lecture et écriture* (créer et modifier
  tâches, notes, étapes, priorités, échéances, statuts, clients, pièces jointes, projets).
- **Actions destructrices** : désactivées par défaut. Même autorisées, `delete_task`
  exige `confirm=true` et ne fait que placer la tâche dans la corbeille.
- **Révoquer l'accès** : désactive immédiatement le serveur (les réglages sont relus à
  chaque appel, sans redémarrage).

## 2. Enregistrer le serveur dans Claude Code

Bouton « Enregistrer dans Claude Code » des paramètres, ou en ligne de commande :

```powershell
claude mcp add --scope user taskflow -- "$env:LOCALAPPDATA\Programs\TaskFlow\taskflow-mcp.exe"
```

(adapter le chemin pour la version portable). Vérification :

```powershell
claude mcp list
```

Configuration équivalente (fichier `.mcp.json` d'un projet ou `~/.claude.json`) —
`taskflow-mcp.exe --print-config` l'affiche avec le bon chemin :

```json
{
  "mcpServers": {
    "taskflow": {
      "type": "stdio",
      "command": "C:\\Users\\<vous>\\AppData\\Local\\Programs\\TaskFlow\\taskflow-mcp.exe",
      "args": []
    }
  }
}
```

Option : `--home <dossier>` pour viser un autre dossier de données.

## 3. Outils disponibles

| Outil | Accès | Rôle |
|---|---|---|
| `list_tasks` | lecture | Liste filtrée (vue, statut, projet, client, étiquette, priorité, retard, tri, pagination) |
| `get_task` | lecture | Fiche complète : description, notes, étapes, notes datées, pièces jointes, sous-tâches, rappels, progression |
| `search_tasks` | lecture | Recherche plein texte (titres, descriptions, notes, étapes, clients, projets, étiquettes) |
| `list_task_steps` | lecture | Étapes et progression |
| `list_clients`, `search_clients`, `get_client` | lecture | Clients et leurs tâches (ouvertes, terminées, en retard, urgentes) |
| `list_projects`, `get_project` | lecture | Projets et leurs tâches |
| `list_statuses` | lecture | Statuts valides |
| `get_task_history` | lecture | Historique daté (origine utilisateur / Claude Code) |
| `list_attachments` | lecture | Pièces jointes d'une tâche |
| `get_attachment` | lecture | Contenu réel : image (bloc image), texte, PDF/documents (ressource intégrée ≤ 10 Mo) + chemin local |
| `get_task_image` | lecture | Une image par identifiant, ou toutes les images d'une tâche (5 max), redimensionnées à 1568 px |
| `get_dashboard_summary` | lecture | Synthèse : ouvertes, du jour, en retard, urgentes, par statut |
| `create_task`, `update_task` | écriture | Création / modification (champs fournis uniquement ; `null` efface) |
| `add_task_note` | écriture | Note datée ou commentaire interne |
| `add_task_step`, `update_task_step`, `complete_task_step` | écriture | Étapes |
| `create_client` | écriture | Nouveau client |
| `create_project`, `update_project` | écriture | Projets |
| `add_attachment` | écriture | Pièce jointe depuis un contenu base64 ou texte (20 Mo max) — aucun chemin accepté |
| `delete_task` | destructrice | Mise à la corbeille, avec `confirm=true` |

## 4. Journalisation

Chaque appel est inscrit dans l'historique : outil, tâche concernée, date, action,
résultat, origine « Claude Code ». Les arguments (contenus, textes) ne sont pas
journalisés. Consultation : Paramètres → Intégrations → Historique des actions IA,
ou l'onglet Historique de chaque tâche.

## 5. Dépannage

- « accès désactivé » : activer l'accès dans TaskFlow.
- « lecture seule » : passer en *Lecture et écriture*.
- Le serveur ne démarre pas : lancer `taskflow-mcp.exe --print-config` dans un
  terminal pour vérifier le chemin ; consulter `claude mcp list`.
