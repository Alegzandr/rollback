// Every text of the site in French. en.mjs has the same keys: the build fails when one is missing.

export default {
  lang: 'fr',
  name: 'Français',
  language: { title: 'Langue', close: 'Fermer' },
  title: 'Rollback, les clips de tes parties en une touche',
  description:
    'Rollback garde en mémoire les 5 dernières minutes de ton écran. Appuie sur F8, elles deviennent un clip. Gratuit et open source, pour Windows 10 et 11.',
  skip: 'Aller au contenu',
  nav: { docs: 'Documentation', source: 'Code source', download: 'Télécharger', home: 'Rollback, accueil' },

  hero: {
    title: ['Ton meilleur move', 'est déjà filmé.'],
    text: 'Rollback garde en mémoire les 5 dernières minutes de ta partie. Appuie sur F8 et elles deviennent un clip.',
    button: 'Télécharger pour Windows',
    small: 'Windows 10 et 11, gratuit et open source',
    video: 'Rollback en action : une partie se joue, F8 est pressée, le clip arrive dans la galerie, puis seul le bon moment est gardé.',
    pause: 'Pause',
    play: 'Lecture',
  },

  mix: [
    {
      title: 'Le réflexe de ShadowPlay',
      text: 'Rien à lancer, rien à prévoir. Tu joues, et quand ça vaut le coup, tu appuies. Avec une carte NVIDIA, AMD ou Intel.',
    },
    {
      title: 'Le moteur d’OBS Studio',
      text: 'Rollback filme et encode avec la bibliothèque d’OBS. Pas de scène à créer, pas de débit à calculer.',
    },
    {
      title: 'Et ce qui te manquait',
      text: 'Des clips rangés par heure, une coupe sans perte de qualité et un nettoyage qui ne touche jamais à tes favoris.',
    },
  ],

  adjust: {
    title: 'Cinq minutes, c’est trop long.|Garde le bon moment.',
    text: 'L’action est à la fin, juste avant ton appui sur F8. Tire le début, tire la fin, et c’est prêt.',
    image: 'L’éditeur de Rollback : la vidéo, et dessous une frise où les 30 dernières secondes sont sélectionnées',
    points: [
      ['30 secondes déjà prêtes', 'Pour 15 secondes, 1 minute ou tout le clip, il suffit d’un clic.'],
      ['Aucune perte de qualité', 'La vidéo est coupée, jamais réencodée. Tu gardes l’image d’origine, sans attendre d’export.'],
      ['Discord, TikTok, YouTube, X', 'Un clic prépare un fichier prêt à poster, avec ta voix dedans. Pour aller plus loin, un autre ouvre ton clip dans SelfCut, un éditeur gratuit dans ton navigateur.'],
    ],
  },

  gallery: {
    title: '« C’était hier, vers 21 h. »|Ça suffit pour le retrouver.',
    text: 'Tes clips sont rangés à leur heure, une ligne par jour. Survole un clip pour le parcourir, clique pour l’ouvrir à cet instant précis.',
    image: 'La galerie de Rollback : les clips du jour en grand, puis une ligne par jour avec chaque clip à son heure',
  },

  choices: {
    title: 'Rien à régler.|C’est déjà fait.',
    text: 'Installe-le et joue. Si tu veux changer quelque chose, tout tient sur un seul écran.',
    rows: [
      ['Image', '1080p à 60 images par seconde', 'Net et fluide, sans remplir ton disque. Tu peux monter jusqu’à la résolution de ton écran et 120 images par seconde.'],
      ['Format', 'Le meilleur de ta carte graphique', 'AV1, sinon HEVC, sinon H.264. Rollback les essaie et garde le premier qui marche vraiment.'],
      ['Son', 'Le PC et ton micro, séparés', 'Sur deux pistes. Rollback suit ton casque quand tu en changes, et son bip ne s’entend jamais dans le clip.'],
      ['Place', 'Un dixième de ton disque', 'Au-delà, les plus vieux clips partent à la corbeille. Jamais tes favoris.'],
    ],
  },

  quiet: {
    title: 'Pendant ta partie,|il se fait oublier.',
    points: [
      ['Rien à l’écran', 'Pas d’overlay, pas de notification, juste un son.'],
      ['Rien sur ton disque', 'Tout reste en mémoire vive tant que tu n’appuies pas.'],
      ['Pas de fenêtre à garder ouverte', 'Ferme-la, l’enregistrement continue. Il ne reste que le moteur et son icône.'],
      ['Pas de mise à jour en plein match', 'Rollback ne redémarre jamais quand un jeu occupe tout l’écran.'],
    ],
  },

  safe: {
    title: 'Tes clips sont à toi,|et à personne d’autre.',
    points: [
      ['Ils restent sur ton PC', 'Pas de compte, pas d’envoi, pas de statistiques.'],
      ['Rien n’est supprimé pour de bon', 'Le nettoyage passe par la corbeille de Windows.'],
      ['Le code est public', 'Et Rollback s’installe sans droits administrateur.'],
      ['Il filme de l’extérieur', 'Rien n’est chargé dans ton jeu, sauf en vrai plein écran exclusif.'],
    ],
    link: 'Ce qu’il faut savoir sur les anti-triches',
  },

  get: {
    title: 'Installe-le avant|ta prochaine partie.',
    button: 'Télécharger Rollback',
    small: 'Windows 10 ou 11, 64 bits',
    or: 'Ou dans PowerShell',
    copy: 'Copier',
    copied: 'Copié',
    warning: 'Rollback n’est pas signé, Windows peut donc afficher un avertissement.',
    link: 'Que faire dans ce cas',
  },

  footer: {
    credits: 'Images de jeu, raccourcies et recadrées : Overwatch 2 par <a href="https://archive.org/details/2026-12-02_-_Overwatch">Feureau</a> (<a href="https://www.gnu.org/licenses/gpl-3.0.html">GPL 3.0</a>) et Dota 2 par <a href="https://archive.org/details/viper-grandmaster">gharren</a> (<a href="https://creativecommons.org/licenses/by-nc-sa/4.0/">CC BY-NC-SA 4.0</a>).',
    legal:
      'Rollback est un projet indépendant, sous licence GPL 3. Il n’est ni édité ni approuvé par NVIDIA ou par le projet OBS. NVIDIA et ShadowPlay sont des marques de NVIDIA Corporation. Overwatch est une marque de Blizzard Entertainment et Dota une marque de Valve, qui ne sont pas liés à Rollback.',
  },

  docs: {
    title: 'Documentation de Rollback',
    heading: 'Documentation',
    description: 'Installer Rollback, sauvegarder et ajuster un clip, changer les réglages, comprendre les anti-triches et résoudre un problème.',
    intro: 'Joue, appuie sur F8, garde le bon moment. Le reste est ici si tu en as besoin.',
    contents: 'Sommaire',
    sections: [
      ['install', 'Installer', `
<p>Il te faut Windows 10 (version 2004 ou plus récente) ou Windows 11, en 64 bits. <a href="{download}">Télécharge l’installeur</a> et ouvre-le, ou colle cette commande dans PowerShell :</p>
{command}
<p>Rollback démarre aussitôt et ajoute son icône près de l’horloge. Il se lancera ensuite avec Windows, sans ouvrir de fenêtre.</p>
<h3 id="warning">Si Windows affiche un avertissement</h3>
<p>Les certificats de signature sont payants et Rollback n’en a pas, donc Windows ne le reconnaît pas.</p>
<ul>
<li>SmartScreen dit que Windows a protégé ton ordinateur : clique sur « Informations complémentaires », puis sur « Exécuter quand même ».</li>
<li>Si le Contrôle intelligent des applications est activé, il bloque Rollback, sans exception possible.</li>
</ul>
<p>Pour vérifier que ton fichier vient bien du dépôt, compare son empreinte avec <code>SHA256SUMS</code>, publié à côté de chaque version.</p>`],
      ['save', 'Sauvegarder un clip', `
<p>Appuie sur <kbd>F8</kbd> pendant ta partie. Les 5 dernières minutes sont écrites dans <code>Vidéos\\Rollback</code>, et tu entends un son :</p>
<ul>
<li>deux notes qui montent : ton clip est sauvegardé,</li>
<li>deux notes qui descendent : il ne l’est pas. Ouvre Rollback, la galerie te dit pourquoi.</li>
</ul>
<p>Rollback filme ton écran principal, bureau compris. Le son du PC et ton micro sont sur deux pistes séparées.</p>
<h3>L’icône près de l’horloge</h3>
<p>Double-clique dessus pour ouvrir la galerie. Un clic droit permet d’ouvrir ou de fermer Rollback, et de le mettre à jour quand une version est prête. Fermer la fenêtre n’arrête pas l’enregistrement, fermer Rollback depuis l’icône l’arrête, et ferme aussi la fenêtre.</p>
<p>La fenêtre se ferme toute seule quand un jeu passe devant, pour lui laisser la mémoire. Si tu ajustais un clip, elle revient après la partie.</p>`],
      ['adjust', 'Garder le bon moment', `
{adjust}
<p>Ouvre un clip : ses 30 dernières secondes sont déjà sélectionnées. Déplace le début et la fin, puis clique sur « Garder ce moment ». Le moment prend la place de l’enregistrement, qui part à la corbeille.</p>
<p>La vidéo n’est pas réencodée, donc le début se cale sur des points précis, un par seconde, marqués sur la frise. Ce que tu vois est ce que tu gardes.</p>
<table>
<thead><tr><th>Touche</th><th>Action</th></tr></thead>
<tbody>
<tr><td><kbd>Espace</kbd></td><td>Lire ou mettre en pause</td></tr>
<tr><td><kbd>Gauche</kbd> <kbd>Droite</kbd></td><td>Bouger de 0,1 s, ou de 1 s avec <kbd>Maj</kbd></td></tr>
<tr><td><kbd>I</kbd> <kbd>O</kbd></td><td>Placer le début ou la fin ici</td></tr>
<tr><td><kbd>Entrée</kbd></td><td>Garder ce moment</td></tr>
<tr><td><kbd>F</kbd></td><td>Mettre en favori</td></tr>
<tr><td><kbd>Suppr</kbd></td><td>Supprimer le clip</td></tr>
<tr><td><kbd>Échap</kbd></td><td>Revenir à la galerie</td></tr>
</tbody></table>
<h3>Pour Discord, TikTok, YouTube et X</h3>
<p>Une fois le moment gardé, « Exporter pour les réseaux » prépare un fichier prêt à poster : moins de 20 Mo pour Discord, vertical pour TikTok, Reels et Shorts. Le jeu et ton micro sont mixés, donc tout le monde entend les deux. Le fichier va dans le dossier <code>Exports</code>, à côté de tes clips, et ton clip ne change pas. Si tu redemandes le même export, Rollback te le redonne aussitôt, sans refaire de fichier.</p>
<h3>Pour le monter</h3>
<p>« Monter dans SelfCut » ouvre ton clip dans <a href="https://selfcut.alegzandr.com">SelfCut</a>, un éditeur qui tourne dans ton navigateur. Le clip passe directement de Rollback à la page, sans quitter ton PC. Accepte l’accès si ton navigateur le demande.</p>
<h3>Si tu joues en 4/3</h3>
<p>Un jeu en 4/3 étiré l’est aussi dans le clip, comme sur ton écran. Si c’est ton bureau qui est moins large que le 16/9, Rollback étire l’image à la lecture et un bouton de l’éditeur rend le format d’origine.</p>`],
      ['gallery', 'Retrouver un clip', `
{gallery}
<p>La Frise pose chaque clip à son heure, avec une ligne par jour. Une journée va de 6 h à 6 h, pour ne pas couper tes soirées en deux. La Liste est plus pratique pour remonter loin.</p>
<ul>
<li>Passe la souris sur un clip pour le parcourir. Un clic l’ouvre à cet instant.</li>
<li>Les flèches du clavier vont d’un clip à l’autre.</li>
<li>L’étoile met un clip en favori : le nettoyage ne le supprimera jamais.</li>
<li>« Ouvrir le dossier » montre le fichier dans l’Explorateur. C’est un MP4 normal, à envoyer où tu veux.</li>
<li>Un clic droit sur un clip montre tout ce que tu peux en faire.</li>
</ul>
<h3 id="delete">Supprimer et sélectionner</h3>
<p>La poubelle sous un clip ou la touche <kbd>Suppr</kbd> le supprime aussitôt. Tu as une dizaine de secondes pour changer d’avis, avec « Annuler » ou <kbd>Ctrl</kbd> <kbd>Z</kbd>, puis il part à la corbeille de Windows. Seuls les favoris demandent une confirmation.</p>
<p>Un clip supprimé depuis l’Explorateur quitte aussi la galerie.</p>
<p>Pour t’occuper de plusieurs clips à la fois, coche la case dans le coin de leur image, ou sers-toi de <kbd>Ctrl</kbd> et <kbd>Maj</kbd> comme dans Windows. <kbd>Ctrl</kbd> <kbd>A</kbd> sélectionne tout, <kbd>Échap</kbd> désélectionne.</p>`],
      ['settings', 'Changer un réglage', `
<table class="stack">
<thead><tr><th>Réglage</th><th>Par défaut</th><th>Bon à savoir</th></tr></thead>
<tbody>
<tr><td>Raccourci</td><td>F8</td><td>Une touche ou une combinaison. Windows se réserve F12.</td></tr>
<tr><td>Durée des clips</td><td>5 minutes</td><td>De 2 à 20 minutes. Plus c’est long, plus il faut de mémoire vive, avec un maximum d’un quart de celle du PC.</td></tr>
<tr><td>Résolution</td><td>1080p</td><td>Jusqu’à celle de ton écran, jamais agrandie. Un écran ultra-large garde sa forme.</td></tr>
<tr><td>Images par seconde</td><td>60</td><td>30, 60 ou 120, sans dépasser la fréquence de ton écran.</td></tr>
<tr><td>Son et micro</td><td>Par défaut</td><td>Ceux que Windows utilise. Si l’appareil choisi est débranché, celui de Windows prend le relais.</td></tr>
<tr><td>Son de sauvegarde</td><td>25 %</td><td>Tu l’entends pendant que tu le règles. À 0 %, Rollback reste muet, même quand un clip n’a pas pu être sauvegardé.</td></tr>
<tr><td>Dossier des clips</td><td>Vidéos\\Rollback</td><td>Si tu en changes, Rollback te propose de déplacer tes clips.</td></tr>
<tr><td>Espace maximum</td><td>10 % du disque</td><td>Entre 25 et 200 Go selon ton disque.</td></tr>
<tr><td>Lancer avec Windows</td><td>Activé</td><td>Sans fenêtre, juste l’icône.</td></tr>
</tbody></table>
<p>Changer la durée, la résolution ou les images par seconde vide la mémoire : attends un peu avant ton prochain clip.</p>
<p>Le format vidéo et le HDR n’ont pas de réglage. Rollback prend le meilleur format que ta carte sait encoder, et enregistre en HDR quand Windows l’affiche et que ta carte le permet.</p>`],
      ['space', 'Gérer la place', `
<p>Quand tes clips dépassent l’espace maximum, Rollback met les plus vieux à la corbeille : d’abord ceux que tu n’as pas ajustés, puis les autres. Jamais tes favoris, et jamais pendant une partie.</p>
<p>Si tes favoris remplissent presque tout l’espace, le nettoyage s’arrête et la galerie te prévient. Tes nouveaux clips sont quand même sauvegardés.</p>
<p>Rollback laisse toujours 5 Go libres sur le disque. En dessous, il ne sauvegarde plus. Pense à vider la corbeille, elle compte dans la place occupée.</p>`],
      ['anti-cheat', 'Les anti-triches', `
<p>Rollback ne lit et ne modifie jamais la mémoire d’un jeu. En fenêtré, en sans bordure et dans la plupart des plein écran, il filme l’écran de l’extérieur et ne charge rien dans le jeu.</p>
<p><strong>Il y a une exception.</strong> Un jeu en vrai plein écran exclusif est invisible pour les captures d’écran. Rollback y charge alors le module de capture d’OBS Studio, signé par OBS et sans modification. Il ne le fait pas pour les jeux connus pour le refuser, comme CS2, Destiny 2 ou Roblox. <a href="/no-game-capture.txt">Leur liste</a> est sur ce site, et Rollback la lit à son démarrage, puis toutes les 6 heures.</p>
<p>Aucun éditeur d’anti-triche ne garantit par écrit qu’il accepte Rollback, et nous ne le promettons pas à sa place. Pour que rien n’entre dans ton jeu, joue en sans bordure ou en fenêtré.</p>`],
      ['updates', 'Mises à jour et désinstallation', `
<p>Rollback cherche une nouvelle version à son démarrage, puis toutes les 6 heures. Il l’installe quand il démarre ou quand tu ne touches plus au PC, jamais par-dessus un programme en plein écran. Tu peux aussi le faire tout de suite avec un clic droit sur l’icône.</p>
<p>Pour le désinstaller, passe par les Applications installées de Windows. Tes clips restent dans leur dossier.</p>`],
      ['help', 'Résoudre un problème', `
<details><summary>F8 ne fait rien</summary><p>Un autre programme utilise peut-être cette touche. La galerie te le dit, et tu peux en choisir une autre dans les réglages. Vérifie aussi que l’icône de Rollback est près de l’horloge.</p></details>
<details><summary>Le clip montre mon bureau à la place du jeu</summary><p>Certains jeux se cachent parfois des enregistrements, comme VALORANT. Relancer le jeu règle souvent le problème. Rollback ne force jamais le passage.</p></details>
<details><summary>Un jeu en Vulkan donne une image vide</summary><p>Le plein écran exclusif en Vulkan n’est pas pris en charge. Passe le jeu en sans bordure.</p></details>
<details><summary>Le clip est plus court que prévu</summary><p>La mémoire repart de zéro quand Rollback démarre, quand l’écran change de résolution et quand le PC sort de veille. Elle ne dépasse pas non plus un quart de la mémoire vive du PC.</p></details>
<details><summary>Mon logiciel de montage n’ouvre pas le clip</summary><p>Ton clip est sûrement en AV1, que certains logiciels ne lisent pas encore, dont Premiere. Convertis-le en H.264, par exemple avec HandBrake.</p></details>
<details><summary>Est-ce que je perds des images par seconde ?</summary><p>Un peu, autant qu’avec OBS Studio aux mêmes réglages. Sur notre PC de test, c’est environ 3 % d’images par seconde en moins quand le processeur limite le jeu, et environ 11 % quand la carte graphique est déjà à fond. Il faut aussi de la mémoire vive pour garder 5 minutes : 1,4 Go dans notre essai de 30 minutes.</p><p>Ces chiffres viennent d’un Ryzen 7 9850X3D et d’une RTX 4080 SUPER, avec un jeu de test et des clips en 1080p à 60 images par seconde. Nous n’avons pas encore mesuré de vrais jeux, ni de carte AMD ou Intel. <a href="https://github.com/Alegzandr/rollback/blob/main/docs/performance.md">Toutes les mesures</a> sont publiques, en anglais. Sans carte compatible, c’est le processeur qui encode, et là ça se sent.</p></details>
<details><summary>Où sont les journaux ?</summary><p>Dans <code>%LOCALAPPDATA%\\Rollback\\logs</code>. Joins <code>engine.log</code> et <code>obs.log</code> quand tu <a href="{issues}">signales un problème</a>.</p></details>`],
    ],
  },
};
