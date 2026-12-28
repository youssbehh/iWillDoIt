# iWillDoIt — guide d'utilisation

iWillDoIt gère vos tâches, clients et projets, entièrement sur votre ordinateur :
aucune donnée n'est envoyée sur Internet.

## Démarrer

- Double-cliquez sur l'icône **iWillDoIt** du Bureau.
- Fermer la fenêtre ne quitte pas iWillDoIt : l'application reste dans la zone de
  notification (en bas à droite) pour les rappels. Clic droit sur l'icône → *Quitter*.

## Ajouter une tâche

- Tapez un titre dans **Nouvelle tâche…** puis Entrée.
- De n'importe où : **Ctrl+Alt+N** ouvre iWillDoIt, le curseur dans ce champ.
- Si un projet ou un client est filtré, la nouvelle tâche lui est rattachée.

## La fiche d'une tâche

Cliquez sur une tâche pour ouvrir sa fiche à droite :

- titre, description, échéance (`24/12/2026`, `24/12`, `demain`, `+3`), heure ;
  bouton **Enregistrer** (ou Entrée dans un champ) ;
- statut, priorité, projet : enregistrés dès le choix ;
- clients et étiquettes ;
- étapes avec progression, sous-tâches ;
- **pièces jointes** : *Joindre un fichier…*, glisser-déposer depuis l'Explorateur,
  ou **Ctrl+V** pour coller une capture d'écran ;
- notes datées, chronomètre, rappels (`25/12/2026 09:30`), historique complet ;
- partage : copier le texte, exporter en ZIP (avec les fichiers) ou en JSON,
  enregistrer comme modèle ;
- corbeille : récupérable depuis *Corbeille* ; la suppression définitive demande
  un second clic.

## Vues

- **Liste** : le chevron ▸ déplie les sous-tâches d'une tâche. Chaque ligne montre la
  priorité, les étiquettes, les pièces jointes (PJ), les étapes, les sous-tâches et l'échéance.
- **Kanban** : glissez les cartes d'une colonne à l'autre ; les mêmes mentions y figurent.
- **Tableau blanc** : post-it libres (glisser pour déplacer, ◐ pour la couleur) et outils
  de dessin : crayon, rectangle, ellipse, ligne, flèche, texte, **lien** entre deux tâches
  (cliquez sur la tâche de départ puis sur celle d'arrivée), gomme, annuler. Six couleurs,
  trois épaisseurs, plusieurs tableaux. *Exporter SVG* enregistre tout le tableau,
  *Exporter PNG* la partie visible. Le bouton *Au tableau* d'une fiche y pose la tâche.
- Aujourd'hui, À venir, Toutes, Urgentes, Archivées, Corbeille.
- Filtres par projet et client, tri, affichage des tâches terminées.
- La recherche en haut cherche partout : titres, descriptions, notes, étapes,
  clients, projets, étiquettes.

## Fenêtre flottante

**Ctrl+Alt+Espace** (ou *Fenêtre flottante ↗*) ouvre une petite fenêtre toujours
au premier plan : onglets Aujourd'hui, Urgentes, Toutes, À venir, sous-tâches dépliables. ◎ lance le **mode
concentration** : une seule tâche, son chronomètre et ses étapes. 📌 détache la
fenêtre du premier plan.

## Clients et projets

Pages dédiées : fiche, tâches liées, *Voir dans les tâches* pour filtrer.

## Rappels

Chaque nouvelle tâche reçoit les rappels par défaut (à l'échéance et en cas de
retard). Les notifications Windows s'affichent tant que iWillDoIt tourne (activez
*Lancer iWillDoIt avec Windows* dans les paramètres).

## Sauvegardes

Une sauvegarde automatique est faite chaque jour (10 conservées). Paramètres →
*Sauvegarder maintenant*, *Vérifier*, *Restaurer* (une sauvegarde de l'état
actuel est faite avant). Les données sont dans `%APPDATA%\iWillDoIt`.

## Claude Code

Voir [CLAUDE_CODE.md](CLAUDE_CODE.md). En bref : Paramètres → activer l'accès,
choisir la permission, puis *Copier la commande* et la coller une fois dans un
terminal.

## Menu

Le bouton « < » en haut du menu de gauche le réduit à ses icônes (réglage mémorisé).
Le tableau de bord liste aussi les tâches récemment créées ou modifiées.
