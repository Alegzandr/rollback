# Rollback, étape 2 : interface

À lancer une fois l'étape 1 validée en jeu.

Nom affiché : Rollback. Nom du dépôt, du paquet et des exécutables : `rollback-clips`, pour éviter les homonymes.

## But

Une galerie et un écran de re-cut, dans une fenêtre qui s'ouvre vite, coule bien, et disparaît complètement quand on ne la voit pas.

## Écrans retenus

Maquettes de référence : https://claude.ai/artifact/Wdp58Px294zoHSwpr6mCgg (page « Rollback, charte et écrans »). Règles de style : `charte/DESIGN.md`, qui fait foi pour les couleurs, les tailles et les composants.

- **Galerie, vue Frise (par défaut)** : une ligne par jour, chaque clip posé à son heure. Une journée va de 6 h à 6 h, pour ne pas couper une soirée. L'échelle s'adapte aux heures des clips affichés. Quand deux clips se chevauchent, le plus récent passe devant.
- **Galerie, vue Liste** : pour retrouver d'anciens clips. Liste par jour avec durée, poids et état, raccourcis par mois, aperçu à droite.
- La dernière vue choisie est mémorisée. « Gardés » est une entrée du menu latéral et filtre les deux vues.
- **Re-cut** : une seule frise, F8 à droite, de plus en plus précise en approchant de F8. Sélection proposée : les 30 dernières secondes. Boutons « Début ici », « Fin ici » et pas de 0,1 s, car la frise est peu précise loin de F8.
- **Réglages** : chaque ligne montre ce que Rollback a choisi, pourquoi, et permet de le changer.
- **Menu latéral** : Clips, Gardés, Réglages, et l'espace utilisé en bas. Absent du re-cut, pour laisser toute la largeur à la frise.
- **États** : vide, chargement, erreur et succès sont prévus sur chaque écran.
- **Style** : gris neutres et un seul accent, le jaune `#FFDD14` du logo, réservé à l'action principale, à l'élément actif et à la sélection. Police Oxanium embarquée. Thème sombre ou clair, selon Windows, sans réglage.
- **Logo** : fichiers SVG dans `charte/logo/`. Le nom ROLLBACK est un dessin, jamais retapé dans une police. Sous 48 px, version sans les coupes.

## Règle numéro un

**Fenêtre fermée ou réduite : aucun processus Electron.**

- Fermer la fenêtre quitte l'application.
- Réduire la fenêtre la quitte aussi après 30 secondes. À la réouverture, l'utilisateur retrouve la même vue, le même clip, la même sélection et la même position.
- Un export en cours continue, car il tourne dans le moteur Rust.
- Fenêtre visible mais inactive, par exemple sur un second écran pendant une partie : lecture en pause, aucune animation, aucun rendu.
- Pas de lancement au démarrage de Windows. Seul le moteur démarre.

## Budgets

À mesurer sur la version installée, pas en développement. Un budget dépassé bloque la livraison.

| Mesure | Budget |
|---|---|
| Processus Electron, fenêtre fermée | 0 |
| Ouverture jusqu'à la galerie visible | Moins de 1 s |
| Ouverture du dernier clip, prêt à couper | Moins de 1,5 s |
| RAM totale, galerie ouverte | Moins de 250 Mo |
| RAM totale, re-cut en cours | Moins de 450 Mo |
| Processeur, fenêtre ouverte sans action | Moins de 0,5 % |
| Déplacement d'une poignée | Fluide à la fréquence de l'écran |
| Image affichée après déplacement dans la vidéo | Moins de 100 ms |
| JavaScript chargé au démarrage | Moins de 200 Ko compressé |

RAM : additionner tous les processus Electron.

## Répartition du travail

**Le moteur Rust fait tout ce qui est lourd** : miniatures, forme d'onde, lecture de la base, découpe, export, conversion HDR vers SDR, nettoyage.

**L'interface affiche et envoie des ordres.** Elle ne lance jamais FFmpeg et ne lit jamais la base directement.

## Règles techniques

### Processus
- Une seule fenêtre, un seul processus de rendu.
- Isolation du contexte et bac à sable activés, pas de Node dans la page.
- Communication avec le moteur par canal nommé local. Aucun port réseau ouvert.

### Démarrage
- Un seul paquet pour la galerie, l'écran de re-cut chargé juste après.
- Cache de code V8 activé.
- Fenêtre affichée seulement quand la galerie est prête, pour éviter l'écran blanc.
- Aucune requête réseau au démarrage. Polices embarquées.

### Galerie
- Miniatures en images fixes, créées par le moteur au moment de la sauvegarde.
- Seules les miniatures visibles sont chargées, en Frise comme en Liste.
- Seuls les jours proches de la zone visible sont dans la page.
- Aperçu vidéo au survol : un seul lecteur à la fois, libéré dès que la souris sort.

### Re-cut
- Timeline dessinée dans un canvas, redessinée seulement quand quelque chose change.
- Le déplacement des poignées et de la tête de lecture ne passe pas par l'état React.
- Décodage vidéo par la carte graphique, à vérifier pour AV1, HEVC et H.264.
- Les deux pistes audio doivent s'écouter et se régler séparément. Une balise vidéo classique n'en lit qu'une, donc valider la solution dans un prototype avant de construire l'écran.
- Vidéo et mémoire libérées en quittant l'écran.

### Dépendances
- React, et rien d'autre sans justification écrite : ni bibliothèque de composants, ni bibliothèque d'animation, ni gestionnaire d'état lourd.
- Installeur : retirer les langues de Chromium inutiles et le correcteur orthographique.

### Animations
- Courtes, et seulement sur la position et l'opacité.
- Aucune animation en boucle, aucun flou plein écran.

## Autonettoyage

- L'utilisateur règle l'espace maximum et la durée avant suppression (7 jours par défaut), avec une estimation du nombre de clips.
- Un clip ni gardé, ni coupé, ni partagé part à la corbeille Windows une fois ce délai passé.
- Si l'espace maximum est atteint, les plus anciens clips non gardés partent en premier.
- Un clip gardé n'est jamais supprimé. Si les clips gardés remplissent l'espace à eux seuls, afficher une alerte dans l'interface.
- Aucun nettoyage pendant une partie.

## Transparence

Une ligne dans les réglages, avec les valeurs réelles :

> Moteur : 60 Mo · Buffer : 1,1 Go pour 5 min · Interface : fermée pendant tes parties

## Ordre de travail

1. Fenêtre vide avec ouverture, fermeture et reprise d'état. Mesurer les budgets de départ.
2. Prototype de lecture vidéo avec deux pistes audio, en AV1, HEVC et H.264.
3. Galerie : vue Frise, puis vue Liste.
4. Re-cut.
5. Réglages et autonettoyage.
6. Script qui mesure tous les budgets et écrit `BUDGETS.md`.

S'arrêter après chaque point pour que je teste.

## Si un budget ne passe pas

Ne pas l'augmenter en silence. Donner la mesure, la cause et les options.

## Règles

- Commits sans mention « Co-authored by ».
