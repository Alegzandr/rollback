# Rollback, étape 1 : moteur de clipping

Nom affiché : Rollback. Nom du dépôt, du paquet et des exécutables : `rollback-clips`, pour éviter les homonymes.

## But

Un exécutable Windows en Rust, sans interface, qui garde en permanence les dernières minutes de l'écran en mémoire. Un raccourci clavier les enregistre dans un fichier.

Il doit marcher sur le bureau et dans n'importe quel jeu, dès le premier lancement, sans scène et sans OBS installé. Tout est automatique par défaut, et tout reste modifiable.

Cette étape sert à valider la capture et la légèreté. Rien d'autre.

## Hors périmètre

Interface, galerie, découpe, partage, nettoyage automatique, installeur, détection de jeu.

## Stack

- Rust, Windows 11 uniquement
- `libobs-rs` (https://github.com/libobs-rs/libobs-rs), figé sur un commit précis car son API est instable
- Version d'OBS figée elle aussi, récupérée par les outils de `libobs-rs`
- Tout le code qui touche à libobs reste dans un seul module, pour pouvoir le remplacer

Avant de coder, lire les exemples du dépôt et vérifier les noms réels des API. Ne rien inventer.

## Réglages

Un fichier `config.toml`, créé avec les valeurs par défaut et relu à chaud. La future interface ne fera que le modifier.

| Réglage | Défaut | Autres valeurs |
|---|---|---|
| Raccourci | F8 | Touche seule ou combinaison avec Ctrl, Alt, Maj, Win |
| Durée du clip | 5 min | De 15 s au maximum permis par la RAM |
| Codec | Auto | AV1, HEVC, H.264, processeur |
| Résolution | Native | Toute résolution inférieure |
| Images par seconde | Auto | Toute valeur jusqu'à la fréquence de l'écran |
| HDR | Auto | Toujours SDR |

Pour chaque valeur « Auto », écrire dans les logs ce qui a été choisi et pourquoi.

## Comportement

### Vidéo
- Capture de l'écran principal. Jamais de capture de jeu par injection.
- Tester les deux méthodes de capture d'écran d'OBS, DXGI et Windows Graphics Capture, puis garder la meilleure selon les mesures.
- Résolution native, sans plafond.
- Aucun plafond d'images par seconde autre que la fréquence de l'écran et ce que l'encodeur tient réellement.
- En « Auto », prendre le plus grand diviseur entier de la fréquence de l'écran qui ne dépasse pas 120. Exemples : 60 Hz donne 60, 144 Hz donne 72, 240 et 480 Hz donnent 120.

### HDR
- Si le HDR est actif dans Windows et que l'encodeur gère le 10 bits, enregistrer en HDR10 avec les bonnes métadonnées.
- H.264 et encodage par le processeur : toujours en SDR, avec une conversion propre des couleurs.
- Le fichier HDR n'est jamais modifié. La conversion en SDR se fera à la demande, dans une étape suivante. Vérifier dès maintenant qu'un clip HDR se convertit correctement avec FFmpeg.
- Si le HDR est activé ou désactivé en cours de route, redémarrer le buffer dans le bon format.

### Encodage
- En « Auto », premier encodeur matériel qui fonctionne (NVENC, AMF ou Quick Sync) dans cet ordre : AV1, HEVC, H.264.
- Ne pas se fier à une liste de modèles de cartes. Au démarrage, encoder réellement quelques images avec les réglages demandés, puis passer au codec suivant en cas d'échec ou si la cadence n'est pas tenue.
- Si aucun codec ne tient la cadence, baisser les images par seconde avant la résolution, et le signaler dans les logs.
- Mémoriser le résultat, et refaire le test si la carte, le pilote, l'écran ou les réglages changent.
- Avec deux cartes graphiques, utiliser celle qui affiche l'écran capturé.
- Repli par le processeur (x264, réglage rapide) seulement si aucun encodeur matériel ne marche ou si l'utilisateur le force. Dans ce cas, partir de 1080p et 60 images par seconde, car l'impact en jeu est fort.
- Qualité constante et élevée, pas de débit fixe. Le clip doit pouvoir être gardé tel quel, sans réencodage.
- Régler la qualité séparément pour chaque codec, afin d'obtenir un rendu visuel équivalent.
- Une image clé par seconde, pour faciliter la découpe plus tard.

### Audio
- Piste 1 : son du PC, stéréo.
- Piste 2 : micro par défaut, forcé en mono et centré.
- Suivre les périphériques par défaut de Windows, même s'ils changent en cours de route.
- Sans micro branché, continuer avec la piste 1.

### Buffer
- En RAM uniquement. Rien n'est écrit sur le disque avant le raccourci.
- Limite de sécurité : un quart de la RAM du PC. Si elle est atteinte, les images les plus anciennes sortent en premier.
- Mesurer en continu le débit réel et exposer, dans un fichier d'état ou une API locale, ces estimations :
  - RAM utilisée pour la durée choisie
  - durée maximale possible sur ce PC
  - taille moyenne d'un clip
- Avant toute mesure, donner une estimation prudente selon la résolution, les images par seconde et le codec.

### Sauvegarde
- Raccourci global, qui fonctionne en plein écran et quand un jeu tourne en administrateur.
- Si le raccourci est déjà pris par une autre application, le signaler. Ne pas échouer en silence.
- Un son confirme que le fichier est bien écrit, un son différent signale un échec.
- Aucun affichage par-dessus le jeu : ni overlay, ni popup, ni notification Windows.
- Le buffer continue de tourner pendant et après la sauvegarde.
- Fichier MP4 dans `Vidéos\Rollback`, nommé `AAAA-MM-JJ_HH-MM-SS_application.mp4`, avec le nom de l'application au premier plan.

### Robustesse
- Reprendre seul après une veille, un changement de résolution, un écran débranché ou un redémarrage du pilote graphique.
- Suspendre la capture quand la session Windows est verrouillée.
- Icône système gérée par le moteur Rust, avec trois actions : Pause, Ouvrir le dossier, Quitter.
- Logs dans un fichier.

## Contrat avec la future interface

- Le moteur ne dépend jamais de l'interface. Il démarre, enregistre et sauvegarde sans elle.
- L'interface Electron sera un processus séparé, lancé depuis l'icône système. Fermer la fenêtre quittera tous les processus Electron. Rien ne restera en arrière-plan.

## Critères de réussite

| Test | Attendu |
|---|---|
| Premier lancement | Le buffer tourne sans aucune question |
| Bureau, Valorant, Apex, osu!, CS2 | Clip correct, sans option de lancement pour CS2 |
| Plein écran exclusif et fenêtré sans bordure | Pas d'image noire ni figée |
| Raccourci simple et combinaison | Fonctionnent dans tous les jeux testés |
| Sauvegarde | Son de confirmation en moins de 3 secondes, rien à l'écran |
| Clip de 5 minutes | Son et image synchronisés du début à la fin |
| Pistes audio | Deux pistes séparées, micro mono centré |
| HDR | Couleurs fidèles sur un écran HDR, version SDR ni grise ni brûlée |
| Perte de FPS en jeu, à 60 images par seconde | Pas plus que le Replay Buffer d'OBS dans les mêmes conditions, objectif 3 % |
| Processeur, hors repli x264 | Moins de 2 % en moyenne |
| Estimations | Moins de 20 % d'écart avec la taille réelle, après 5 minutes de jeu |
| Soirée de 4 heures | Aucun plantage, mémoire stable |

Mesurer les FPS et la latence avec PresentMon, trois passages sans rien, trois avec l'app et trois avec le Replay Buffer d'OBS, dans la même situation.

## Ordre de travail

1. Capturer l'écran 10 secondes dans un fichier, en SDR, sans buffer.
2. Ajouter les deux pistes audio.
3. Passer au buffer et au raccourci configurable.
4. Ajouter le choix automatique du codec, les images par seconde élevées et les estimations.
5. Ajouter le HDR.
6. Ajouter la robustesse et l'icône système.
7. Écrire `RESULTATS.md` avec FPS en jeu, latence, RAM du buffer et taille du clip pour :
   - chaque méthode de capture
   - AV1, HEVC et H.264
   - 60, 120, 240 et 480 images par seconde

S'arrêter après chaque point pour que je teste en jeu.

## Si ça bloque

Si `libobs-rs` ne permet pas un point du brief, ne pas le contourner en silence. Décrire le blocage, puis proposer la solution de repli : un OBS portable fourni avec l'app, caché et piloté par obs-websocket.

## Règles

- Pas de lecture mémoire ni d'injection dans les jeux.
- Aucune donnée envoyée sur le réseau, sauf le téléchargement des fichiers d'OBS.
- Commits sans mention « Co-authored by ».
