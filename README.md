# iWillDoIt

Gestionnaire de tâches, de projets et de clients pour Windows, léger et entièrement
local : aucun compte, aucun cloud, vos données restent sur votre ordinateur.

## Ce qu'il fait

- Tâches avec sous-tâches, étapes, échéances, rappels, priorités, étiquettes,
  pièces jointes, notes, chronomètre et historique.
- Vues : toutes les tâches, aujourd'hui, à venir, urgentes, Kanban, tableau blanc
  (post-it, dessin, flèches entre tâches, export PNG et SVG).
- Fenêtre flottante toujours visible, raccourcis globaux, zone de notification.
- Clients et projets, recherche instantanée (10 000 tâches sans ralentir).
- Sauvegarde quotidienne (10 gardées) et copie de la base toutes les 30 minutes.
- Mode nuit, interface en français ou en anglais.
- Serveur MCP : Claude Code, Claude Desktop, Cursor, VS Code, Windsurf, Gemini CLI,
  Codex et LM Studio peuvent lire et gérer vos tâches.
- Mise à jour depuis l'application quand une nouvelle version paraît ici.

## Installer

Téléchargez **`iWillDoIt.exe`** dans la dernière
[version publiée](https://github.com/youssbehh/iWillDoIt/releases/latest) et lancez-le :
aucune installation n'est nécessaire. Rangez-le dans un dossier à vous (par exemple
`Documents\iWillDoIt`) avant de le lancer, puis épinglez-le ou créez un raccourci.

Pour brancher un assistant IA, posez aussi **`iwilldoit-mcp.exe`** dans le même dossier.
Les versions suivantes s'installent depuis **Paramètres → Mises à jour et nouveautés**.

## Documentation

- [Guide d'utilisation](docs/USER_GUIDE.md)
- [Connecter un assistant IA (MCP)](docs/CLAUDE_CODE.md)
- [Développement](docs/DEVELOPER.md) et [architecture](docs/ARCHITECTURE.md)
- [Journal des versions](CHANGELOG.md)

## Technique

Rust, interface [Slint](https://slint.dev), SQLite. Un exécutable de 30 Mo,
environ 35 Mo de mémoire.
