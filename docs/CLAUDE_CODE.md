# Connecter iWillDoIt à Claude Code (MCP)

iWillDoIt fournit un serveur MCP local, `iwilldoit-mcp.exe`, installé à côté de
`iWillDoIt.exe`. Il communique avec Claude Code par l'entrée/sortie standard
(STDIO) : **aucun port réseau n'est ouvert**. Il fonctionne même si l'interface
de iWillDoIt est fermée.

## 1. Autoriser l'accès dans iWillDoIt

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
claude mcp add --scope user iwilldoit -- "$env:LOCALAPPDATA\Programs\iWillDoIt\iwilldoit-mcp.exe"
```

(adapter le chemin pour la version portable). Vérification :

```powershell
claude mcp list
```

Configuration équivalente (fichier `.mcp.json` d'un projet ou `~/.claude.json`) —
`iwilldoit-mcp.exe --print-config` l'affiche avec le bon chemin :

```json
{
  "mcpServers": {
    "iwilldoit": {
      "type": "stdio",
      "command": "C:\\Users\\<vous>\\AppData\\Local\\Programs\\iWillDoIt\\iwilldoit-mcp.exe",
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

- « accès désactivé » : activer l'accès dans iWillDoIt.
- « lecture seule » : passer en *Lecture et écriture*.
- Le serveur ne démarre pas : lancer `iwilldoit-mcp.exe --print-config` dans un
  terminal pour vérifier le chemin ; consulter `claude mcp list`.

## 6. Autres assistants IA

Le même serveur `iwilldoit-mcp.exe` fonctionne avec tous les assistants capables de lancer
un serveur MCP local (STDIO). Paramètres → *Autres assistants IA* : **Configurer** écrit
iWillDoIt dans le fichier de l'assistant (copie `.bak` de l'original), **Copier la
configuration** donne l'extrait à coller soi-même.

| Assistant | Fichier |
|---|---|
| Claude Desktop | `%APPDATA%\Claude\claude_desktop_config.json` |
| Cursor | `%USERPROFILE%\.cursor\mcp.json` |
| VS Code (Copilot) | `%APPDATA%\Code\User\mcp.json` (section `servers`) |
| Windsurf | `%USERPROFILE%\.codeium\windsurf\mcp_config.json` |
| Gemini CLI | `%USERPROFILE%\.gemini\settings.json` |
| Codex (OpenAI) | `%USERPROFILE%\.codex\config.toml` (`[mcp_servers.iwilldoit]`) |
| LM Studio | `%USERPROFILE%\.lmstudio\mcp.json` |

Les permissions (lecture seule, écriture, actions destructrices) et la journalisation
s'appliquent à tous les assistants. **ChatGPT** n'accepte que des serveurs MCP en ligne
(HTTPS, joignables depuis Internet) : iWillDoIt restant sur votre poste, il ne peut pas s'y
connecter sans exposer vos données sur Internet, ce que l'application ne fait pas.
