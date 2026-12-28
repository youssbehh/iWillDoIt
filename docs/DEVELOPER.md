# iWillDoIt — documentation développeur

## Prérequis (Windows)

- Rust stable, chaîne **GNU** (`x86_64-pc-windows-gnu`) : aucun Visual Studio requis.
- GCC (WinLibs, pour compiler SQLite) dans le `PATH`.
- Inno Setup 6 (facultatif, pour l'installateur).

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:LOCALAPPDATA\Programs\winlibs\mingw64\bin;$env:Path"
```

La chaîne MSVC fonctionne aussi si Visual Studio Build Tools est installé.

## Compilation légère

Le dépôt est réglé pour consommer peu de disque et de mémoire (`.cargo/config.toml`,
profils du `Cargo.toml`) : 2 tâches de compilation en parallèle, aucune information de
débogage, pas de compilation incrémentale. Une compilation Release complète occupe
environ 1,7 Go dans `target/` ; on peut le supprimer une fois l'exécutable copié.

## Commandes

```powershell
cargo test --workspace                     # tous les tests
cargo run -p taskflow-app                  # interface (debug)
cargo run -p taskflow-mcp -- --print-config
cargo run --release -p taskflow-core --example bench -- C:\Temp\bench 10000
powershell -ExecutionPolicy Bypass -File packaging\build.ps1   # Release + portable + installateur
```

Pour ne pas toucher à ses vraies données pendant le développement :
`$env:TASKFLOW_HOME = "C:\Temp\taskflow-dev"`.

## Organisation

Voir [ARCHITECTURE.md](ARCHITECTURE.md). Règle d'or : l'interface et le serveur MCP
n'appellent que `taskflow_core::Store` ; aucune requête SQL ailleurs que dans
`taskflow-core/src/store` et `db`.

## Ajouter une migration

1. Créer `crates/taskflow-core/src/db/sql/00N_description.sql`.
2. L'ajouter à `MIGRATIONS` dans `db/mod.rs` (ordre croissant, jamais modifier une
   migration publiée).
3. Ajouter un test qui ouvre une base à la version précédente.

## Ajouter un outil MCP

1. Déclarer l'outil dans `taskflow-mcp/src/tools.rs` (nom, niveau d'accès, schéma).
2. L'implémenter dans `handlers.rs` en passant par `Store`.
3. Le tester dans `taskflow-mcp/tests/mcp.rs` (permission refusée + cas nominal).

Le niveau d'accès (`Read`, `Write`, `Destructive`) est contrôlé dans `server.rs`
avant tout appel : un outil ne peut pas contourner les permissions.

## Renommer l'application

`APP_NAME` dans `taskflow-core/src/lib.rs` (dossier de données, nom du serveur MCP),
titre des fenêtres dans `taskflow-app/ui`, `packaging/taskflow.iss` (`AppName`).
