# Guide d’utilisation de Spacewise

> Versions : [English](guide.en.md) · [Español](guide.es.md). Les versions disent la même chose ; si elles diffèrent un jour, c’est la version espagnole (`guide.es.md`) qui fait foi.

Ce guide s’adresse aux personnes qui ne sont pas techniciennes. Il explique, écran par écran, ce que fait Spacewise et comment
l’utiliser sans souci. Les noms des boutons et des écrans sont ceux que vous voyez dans la version française de l’application.

## Sommaire

1. [Ce que Spacewise fait et ne fait pas](#1-ce-que-spacewise-fait-et-ne-fait-pas)
2. [Installation](#2-installation)
3. [Première analyse et écran Résumé](#3-première-analyse-et-écran-résumé)
4. [Explorer](#4-explorer)
5. [Nettoyage](#5-nettoyage)
6. [Nettoyage planifié](#6-nettoyage-planifié)
7. [Paramètres](#7-paramètres)
8. [Mises à jour](#8-mises-à-jour)
9. [La ligne de commande (spacewise-cli)](#9-la-ligne-de-commande-spacewise-cli)
10. [Confidentialité, problèmes et rapports](#10-confidentialité-problèmes-et-rapports)

## 1. Ce que Spacewise fait et ne fait pas

Spacewise vous montre ce qui occupe de la place sur vos disques et vous aide à libérer ce dont vous n’avez pas besoin : fichiers
temporaires, caches de programmes, téléchargements de mises à jour et choses semblables.

Ce qu’il **fait** :

- Il mesure vos disques et montre le résultat sous forme de graphiques et de listes.
- Il propose ce qui peut être nettoyé, avec une explication de **ce que vous perdez** dans chaque cas.
- Il montre un **aperçu** avant de toucher à quoi que ce soit. Tant que vous ne confirmez pas, rien n’est déplacé ni supprimé.

Ce qu’il **ne fait pas** :

- **Il ne supprime jamais rien en dehors de ses règles.** Il ne nettoie que des endroits connus, rangés dans une liste fermée à
  l’intérieur du programme. Vos documents et vos photos ne figurent pas dans cette liste (dans Téléchargements, il peut
  seulement proposer des installeurs, à vérifier par vous). Les zones système apparaissent comme protégées, avec un
  cadenas : elles sont seulement mesurées. Ce n’est que si vous le demandez (doublons ou mode expert) que quelque chose
  d’autre va dans la Corbeille.
- **Ce que Spacewise nettoie lui-même va dans la Corbeille,** et vous pouvez le récupérer à partir de là. Ce que
  suppriment les outils externes (npm, pnpm…) et les nettoyages d’administrateur n’y va pas et **ne peut pas être
  récupéré** ; l’application le dit avant que vous confirmiez. La suppression définitive du reste est facultative,
  réservée à quelques règles sûres, et demande une confirmation supplémentaire (voir [Nettoyage](#5-nettoyage)).
- **Il n’utilise pas le réseau**, sauf pour vérifier s’il existe une nouvelle version (et cela peut être désactivé dans les
  Paramètres) et, seulement si vous l’autorisez, pour envoyer des rapports d’erreur.
- L’application s’exécute toujours sans droits d’administrateur. Ce n’est que lorsque vous demandez quelque chose qui en a besoin
  que Windows vous le demande d’abord (voir [Nettoyer en tant qu’administrateur](#nettoyer-en-tant-quadministrateur)).
- **Il ne nettoie pas les disques réseau,** même s’il les analyse. **Sur les disques amovibles** (une clé USB, par exemple),
  il ne nettoie que s’ils sont en NTFS avec la Corbeille activée : uniquement des fichiers, toujours vers la Corbeille et
  après une confirmation à part qui nomme le disque ; rien n’est coché d’office, et les nettoyages par des outils ou en
  tant qu’administrateur n’y agissent pas. Les autres disques amovibles sont analysés, mais pas nettoyés. Les lecteurs
  de CD et les disques RAM ne sont pas analysés.

## 2. Installation

### Avant de commencer

- Spacewise est prévu pour **Windows 10 (version 22H2 ou ultérieure) et Windows 11, en 64 bits**.
- Il a besoin de **WebView2** (le moteur de pages de Microsoft). S’il n’est pas installé, l’application le dit et n’ouvre aucune fenêtre.

### Installeur

L’installeur installe Spacewise **pour votre compte seulement**, dans `C:\Users\usuario\AppData\Local\Programs\Spacewise`.
Il ne demande pas de droits d’administrateur et ne vous laisse pas choisir un autre dossier.

Tant que la signature payante n’est pas en place, Windows peut afficher un avertissement **SmartScreen** (« Windows a protégé votre ordinateur »)
quand vous ouvrez l’installeur. C’est normal pour un programme sans signature payante. Pour continuer, cliquez sur « Informations complémentaires »
puis sur « Exécuter quand même ». Si vous préférez vérifier d’abord le téléchargement, le [guide de signature](signing.en.md) explique comment
consulter son empreinte (SHA-256).

### Version portable

La version portable est un zip qui ne s’installe pas. Décompressez-la dans un dossier à elle, vide, et ouvrez
`Spacewise.exe`.

**Vous pouvez la mettre dans n’importe quel dossier** : le Bureau, Téléchargements, `D:\Tools`, une clé USB. La version portable ne refuse pas de démarrer à cause des autorisations de son dossier ou du disque où elle se trouve. Son dossier `data\` reçoit ses propres autorisations chaque fois que c’est possible (sur un disque FAT32 ou exFAT, ce n’est pas possible, donc il reste sans protection). Ce qui exige vraiment NTFS, c’est le disque fixe que vous **analysez** : un disque fixe en FAT32 ou exFAT est listé, marqué « Format non pris en charge ». Les clés USB et les disques amovibles sont analysés dans n’importe quel format, mais l’analyse en tant qu’administrateur n’existe qu’en NTFS.

Ce qui est différent dans la version portable :

- **Tâches planifiées seulement dans un dossier à elle, sur un disque fixe.** Avec le fichier `portable`, sur un disque fixe (pas une
  clé USB ni un disque réseau) et dans un dossier où seul votre compte peut écrire, la section
  [Nettoyage planifié](#6-nettoyage-planifié) fonctionne avec le `spacewise-cli.exe` de ce dossier. Si vous déplacez le
  dossier, ces tâches ne font plus rien et Spacewise vous le dit à la prochaine ouverture.
- **Elle ne se met à jour que si vous confirmez.** S’il y a une nouvelle version, elle vous le dit. Quand la publication contient le
  zip portable signé, « Télécharger » le récupère, vérifie sa signature et remplace les programmes à la prochaine ouverture de
  Spacewise ; si le remplacement échoue, les programmes précédents restent. Sinon, elle propose « Ouvrir la page de téléchargement ».
- **Elle n’ajoute pas son dossier au chemin de recherche des DLL** : le programme ne charge jamais de bibliothèques à partir de là.

**Où elle garde ses données.** Cela dépend d’un **fichier** appelé `portable` (sans extension) qui doit se trouver dans le même dossier
que `Spacewise.exe` :

- **Avec le fichier `portable`** : les données vont dans le dossier `data` à côté du `.exe`. S’il ne peut pas y écrire, ou si `data` est un
  lien ou un fichier, l’application ne démarre pas et le dit ; elle ne bascule jamais en silence vers l’autre emplacement.
- **Sans lui** : les données vont dans `C:\Users\usuario\AppData\Local\Spacewise`, comme pour la version installée.

**Comment mettre à jour la version portable à la main.** Téléchargez le nouveau zip depuis la page de téléchargement, décompressez-le dans un
nouveau dossier vide, copiez-y votre fichier `portable` et, si vous voulez garder vos données, le dossier `data`. Quand vous avez
vérifié que la nouvelle version fonctionne, supprimez l’ancien dossier.

## 3. Première analyse et écran Résumé

Quand vous ouvrez Spacewise, vous voyez à gauche la liste des **Disques** (avec l’espace libre de chacun), le **Cloud** si
vous utilisez Google Drive pour ordinateur, et les sections **Résumé**, **Explorer**, **Nettoyage**, **Doublons**, **Historique**, **Paramètres** et
**À propos**. Au clavier, Alt et un chiffre de 1 à 7 ouvre chacune d’elles.

La première fois, l’écran de bienvenue vous laisse analyser tout de suite, **Faire la visite guidée** ou **Lire le guide**. La visite guidée vous montre chaque
fonction clic par clic, avec un disque d’exemple : elle ne lit pas et ne touche pas le vôtre. Ce guide est aussi dans l’application,
hors ligne : cliquez sur **?** en haut à droite, ou appuyez sur F1, et il s’ouvre au sujet de l’écran où vous êtes. De là, vous pouvez
chercher, refaire la visite guidée ou ne faire que celle d’un sujet.

La fenêtre se souvient de sa taille et de sa place. Si le moniteur où elle se trouvait n’est plus connecté, elle s’ouvre centrée sur le moniteur principal.

1. Choisissez un disque.
2. Cliquez sur **Analyser maintenant**. Vous voyez ce qui a été lu et « Les plus gros jusqu’ici ». Vous pouvez cliquer sur **Annuler l’analyse** à tout moment ; si
   vous annulez, rien n’est enregistré et l’analyse précédente du disque est conservée.
3. Quand elle se termine, le Résumé montre :
   - **À quoi sert le disque** : une barre par catégorie (Jeux, Applications, Système, Développement, Autres, Fichiers temporaires et
     caches, Fichiers personnels, Cloud, « Système et non comptabilisé » et Libre). **Voir sous forme de tableau** donne la même chose en tableau, avec
     la taille et la part du disque.
   - **Combien on pourrait libérer** : une phrase avec ce qui se recrée tout seul et une autre avec ce qui mérite d’être vérifié
     d’abord. **Choisir ce qu’il faut nettoyer** vous mène à [Nettoyage](#5-nettoyage).
   - **Dans la Corbeille** : ce que prend la Corbeille de ce disque, avec **Vider la Corbeille…**.
   - **Ce qui a changé** : les dossiers qui ont le plus grossi (en rouge, avec un plus) ou rétréci (en vert, avec un moins)
     depuis l’analyse précédente. Cliquez sur l’un d’eux pour le voir sur la carte. Apparaît à partir de la deuxième analyse du disque.

L’analyse ne lit que les noms et les tailles : elle n’ouvre pas vos fichiers. Les fichiers du cloud (OneDrive, par exemple) qui ne sont pas
téléchargés comptent pour 0 octet sur votre disque et ne sont pas téléchargés.

Une taille précédée de **jusqu’à** est un maximum : une partie est décidée par l’outil qui nettoie (npm, pnpm, Windows…) et
ne peut pas être connue à l’avance.

### Différences avec Windows

La somme de ce qui a été analysé ne correspond presque jamais, à l’octet près, à ce que Windows dit être utilisé, et c’est normal :

- **L’analyse totalise plus.** Certains fichiers partagent le même espace sur le disque : Windows en garde une seule copie et l’affiche dans
  plusieurs dossiers (courant avec les composants de Windows et certains outils de développement). D’autres vivent dans le cloud et n’occupent
  de la place que lorsque vous les ouvrez. Spacewise additionne chaque fichier là où il apparaît ; Windows compte ce qui est réellement utilisé. Le Résumé
  le dit avec la phrase « Ce qui a été analysé totalise … de plus que ce que compte Windows ».
- **Windows compte plus.** Ce sont des dossiers système et des dossiers d’autres comptes que votre compte ne peut pas ouvrir, plus ce que
  Windows réserve pour lui-même. Ils apparaissent comme **Système et non comptabilisé**.
  [Analyser en tant qu’administrateur](#analyser-en-tant-quadministrateur) inclut ces dossiers.

Il ne manque rien et il n’y a rien en trop sur votre disque : ce sont deux façons de compter.

### Analyses enregistrées

Quand une analyse se termine, Spacewise l’enregistre sur votre ordinateur, une par disque. La prochaine fois que vous ouvrez l’application, le Résumé de
ce disque montre sa dernière analyse avec sa date, et **Explorer** peut ouvrir sa carte.

Une analyse enregistrée sert à regarder, pas à nettoyer : les fichiers ont pu changer depuis. Pour nettoyer, cliquez sur **Analyser maintenant**.

Tant que l’application reste ouverte, les analyses faites dans celle-ci sont gardées en mémoire : vous pouvez passer d’un disque à l’autre et revenir sans
attendre, et elles sont toujours valables pour nettoyer. Avec de très gros disques, la plus ancienne peut devoir être rouverte.

### Analyser en tant qu’administrateur

La flèche à côté de **Analyser maintenant** ouvre **Analyser en tant qu’administrateur…**. Elle lit l’index des fichiers du disque au lieu de parcourir
dossier par dossier, et Windows vous demande d’abord. Elle inclut aussi les dossiers que votre compte ne peut pas lire, et elle est en général plus rapide. Si
l’index d’un disque ne peut pas être lu, Spacewise fait l’analyse normale.

La prochaine analyse en tant qu’administrateur du même disque ne lit que ce qui a changé depuis la dernière, tant que Windows
garde encore la trace de ces changements ; sinon, elle relit tout l’index.

Pendant qu’il lit l’index d’un gros disque, le programme qui travaille en tant qu’administrateur peut utiliser plusieurs centaines de MB de mémoire
(environ 770 MB avec sept millions de fichiers) ; il les rend à la fin.

Si le dossier où se trouve Spacewise peut être modifié par d’autres comptes du PC (par exemple `D:\Tools` sur beaucoup de PC, un dossier
partagé ou une clé USB en exFAT), l’option s’affiche désactivée et dit pourquoi : à partir de là, Spacewise ne demande pas
de droits d’administrateur, pour que personne d’autre ne puisse remplacer le programme qui les recevrait. Placez Spacewise dans un dossier que
vous seul pouvez modifier, par exemple dans votre dossier utilisateur ; la version installée s’y trouve déjà.

Si vous avez Windows Sandbox ou des conteneurs Windows, leurs couches (`C:\ProgramData\Microsoft\Windows\Containers\Layers` et
`BaseImages`) ne sont mesurées que de cette façon. L’analyse normale n’y entre pas, parce que les ouvrir fait que Windows accumule de la
mémoire jusqu’au redémarrage, et elles apparaissent sous « Système et non comptabilisé ».

### Cloud

Si un disque contient le cache de Google Drive, le Résumé dit combien il occupe et comment le réduire. Spacewise ne
touche pas à ce cache. Dans les dossiers OneDrive qui le permettent, **Libérer de l’espace (reste dans le cloud)** ne laisse le contenu que sur
internet : les fichiers restent visibles et se téléchargent quand vous les ouvrez.

Choisir **Google Drive** à gauche montre ce qu’il utilise sur ce PC. La carte distingue ce que totalisent les fichiers que Google Drive affiche, ce que Windows dit être utilisé (en général tout votre compte Google) et ce qui est téléchargé ici. **Voir la carte** montre ses dossiers par taille, en ne lisant
que les noms et les tailles et sans rien télécharger ; on ne peut rien nettoyer à partir de là. **Ouvrir dans Google** ouvre le stockage de
votre compte dans le navigateur.

## 4. Explorer

**Explorer** vous permet de voir, dossier par dossier, ce qui prend le plus de place. Il faut une analyse du disque ; s’il n’y a qu’une
analyse enregistrée, cliquez sur **Ouvrir la carte enregistrée**.

- Choisissez entre **Tuiles** et **Anneaux**.
- **Un clic sélectionne et un double-clic ouvre.** Au clavier, les flèches déplacent, Espace sélectionne, Entrée ouvre et
  Retour arrière remonte d’un niveau. Le chemin en haut vous amène à n’importe quel niveau précédent.
- Le panneau de droite concerne ce qui est sélectionné : taille, chemin, quelles catégories il contient et ses dossiers du plus grand
  au plus petit. Si le dossier contient quelque chose à nettoyer, **Ajouter au nettoyage** est là.
- **Copier le chemin**, à côté du chemin, le copie pour le coller dans l’Explorateur de fichiers ou dans une console.
- Ce qui est trop petit pour être dessiné est regroupé en « N petits éléments ».
- Le cadenas marque ce qui est protégé : Spacewise n’y touche pas.

### Doublons

**Doublons** a sa propre section dans la barre de gauche. Elle trouve les fichiers ayant le même contenu sur le disque choisi. Chaque
groupe est d’abord fermé, avec le nom du fichier, le nombre de copies et l’espace libéré ; ouvrez-le pour voir où se trouve chaque copie
et cochez celles dont vous n’avez pas besoin. Rien n’est touché tant que vous ne choisissez pas et ne confirmez pas, au moins une copie reste toujours et ce que
vous avez choisi va dans la Corbeille. Il faut une analyse faite à l’instant.

## 5. Nettoyage

Nettoyer demande une analyse faite depuis l’ouverture de l’application. S’il n’y en a pas, l’écran le dit et propose **Analyser maintenant**.

### Choisir ce qu’il faut nettoyer

Chaque ligne est un nettoyage, avec ce qui se passe si vous le faites et sa taille. S’il couvre plusieurs dossiers, vous pouvez l’ouvrir et
en laisser de côté. Ils sont rangés en groupes :

- **Se recrée tout seul** : les programmes le recréent quand ils en ont besoin. Il est coché d’office. Dans **Dossier temporaire de l’utilisateur**, ce qui a été créé ou modifié au cours des dernières 24 heures est conservé.
- **À vérifier d’abord** : vous en avez peut-être encore besoin. Vous le cochez vous-même.
- **Corbeille** : ce que vous avez déjà supprimé et qui occupe encore de la place.
- **Demande des droits d’administrateur** : nettoyé à part (voir [ci-dessous](#nettoyer-en-tant-quadministrateur)).
- **À faire à la main** : Spacewise n’exécute rien ; il vous donne la commande officielle avec un bouton **Copier**, ou **Ouvrir les
  Paramètres** pour aller à l’écran Windows correspondant.
- **Protégé** : seulement mesuré.

Les nettoyages qui utilisent un outil (npm, pnpm, uv…) disent ici même si Spacewise l’exécute tout seul, parce qu’il est vérifié,
ou pourquoi pas : il a besoin de votre autorisation (avec **Autoriser…** sur la même ligne), on ne peut pas lui faire confiance, un fichier de configuration le
bloque ou il n’est pas installé. Ce qui ne peut pas être fait n’a pas de case à cocher et n’est pas compté dans le total.

En bas, vous voyez combien vous en avez choisi et à quoi cela correspond au total. Cliquez sur **Continuer**.

### Relire et nettoyer

L’écran **Voici ce qui sera nettoyé** montre la liste exacte. Rien n’a encore été supprimé.

- En haut, deux chiffres distincts : ce qui **Va dans la Corbeille** et ce qui sera **Libéré à la confirmation**.
- **Voir les fichiers** ouvre la liste des fichiers d’un nettoyage, par dossier et avec une zone de recherche. Si un fichier ne libère rien, elle dit
  pourquoi : protégé, uniquement dans le cloud ou partagé avec un autre dossier. Quand c’est un outil qui nettoie, il n’y a pas de liste, parce que
  l’outil décide de ce qui est inutile.
- Un nettoyage fait par un outil est laissé de côté, avec son motif, si son dossier contient un élément que vous avez
  exclu : l’outil vide tout le dossier et ne saurait pas l’épargner. S’il contient un emplacement protégé (un dossier
  personnel ou du cloud), ce nettoyage n’est pas proposé.
- **Détails** montre comment c’est nettoyé, les dossiers et, s’il utilise un outil, la **commande exacte**.
- **Retirer** laisse un nettoyage de côté, et **Retour au choix** conserve ce que vous aviez coché.
- **Simuler sans supprimer** vérifie tout sans rien changer.

Le bouton qui nettoie dit ce qui va se passer, par exemple « Déplacer 5,5 GB dans la Corbeille ».

Pendant le nettoyage, vous voyez la progression et une liste de ce qui est fait, avec ce que chaque étape a libéré. **Arrêter** met fin aussitôt à
l’outil en cours ; si un dossier est en cours de déplacement, il termine ce dossier, et rien d’autre ne démarre. Si un outil reste en attente
parce qu’un autre programme utilise son cache (par exemple uv avec d’autres programmes uv ouverts), Spacewise l’arrête après quelques
secondes et vous dit qu’il était utilisé. Si vous fermez la fenêtre pendant le nettoyage, Spacewise demande d’abord : **Continuer le nettoyage** ou **Arrêter et fermer**. Un nettoyage d’administrateur déjà commencé se termine seul.

Le titre, les durées, la barre de progression et **Arrêter** restent toujours en haut ; seule la liste défile.

Quand c’est un outil qui nettoie, la **vue terminal** montre sa commande et ce qu’il répond. S’il travaille sans rien écrire, elle
dit depuis combien de temps il tourne et combien d’espace il a libéré ; uv peut prendre plusieurs minutes. Si vous l’arrêtez en cours de route,
le résultat dit ce qu’il avait libéré jusque-là. Vous pouvez aller sur un autre
écran : un avis en haut vous dit comment cela se passe et vous permet de revenir.

### Le résultat

Quand c’est fini, vous voyez l’espace réellement gagné, mesuré sur le disque, et ce qui se trouve dans la Corbeille, qui **occupe toujours
de la place tant que vous ne la videz pas**. Ce qui n’a pas pu être nettoyé vient en premier, avec la raison en mots simples et **Réessayer ce qui a
échoué**. Si un dossier n’a été nettoyé qu’en partie, par exemple parce qu’un programme l’utilisait, Spacewise le dit et ne compte que ce qui est
parti.

### Corbeille et suppression définitive

- Normalement, ce que Spacewise nettoie va dans la Corbeille, et on peut le restaurer à partir de là. Ce que suppriment les outils et les nettoyages d’administrateur, non.
- **Vider la Corbeille…** supprime **tout** ce qui se trouve dans la Corbeille de **ce disque**, pas seulement ce que Spacewise a déplacé.
  Celles des autres disques sont laissées intactes. D’abord, Spacewise vous dit combien il y a à supprimer, puis Windows demande la confirmation
  finale. Si quelque chose d’autre est arrivé dans la Corbeille entre-temps, Spacewise ne supprime rien et vous le dit.
- La Corbeille de chaque disque a une limite. Si un élément seul ne rentre pas, il n’est pas supprimé en silence : il reste où il est.
  Si l’ensemble de ce que vous envoyez dépasse la limite, Windows supprime définitivement ce qui ne rentre pas, sans demander ; c’est pourquoi
  l’écran de relecture le dit d’abord et propose de le supprimer définitivement en connaissance de cause ou d’en envoyer moins. Si cela arrive quand même, le résultat
  dit que c’est supprimé définitivement, pas « dans la Corbeille ».
- Seulement pour quelques nettoyages sûrs, **Supprimer définitivement, sans passer par la Corbeille** apparaît dans **Détails**. Il vous demande de
  confirmer dans l’application, puis dans une boîte de dialogue de Windows sur laquelle l’application ne peut pas cliquer à votre place.

### Nettoyer en tant qu’administrateur

Ce qui appartient à Windows (ses fichiers temporaires, les téléchargements de Windows Update déjà installés, les rapports d’erreurs,
l’installation précédente…) se trouve sous **Demande des droits d’administrateur**, jamais coché pour vous.

1. Cochez ce que vous voulez et cliquez sur **Nettoyer en tant qu’administrateur…**. Chacun de ces nettoyages s’exécute en bloc : on ne peut pas en
   exclure des dossiers.
2. Confirmez la liste. **Rien de tout cela ne va dans la Corbeille** : impossible de revenir en arrière. Les éléments les plus délicats (l’hibernation
   et le magasin de composants de Windows) vous demandent aussi de cocher une case, et se font avec l’outil officiel de Windows.
3. Windows affiche sa propre invite pour `spacewise-helper.exe`, un petit programme qui se trouve à côté de l’application. Tant qu’il n’y a pas de
   signature payante, elle dit « Éditeur inconnu ». Si vous dites non, rien n’est fait.

Ce petit programme se ferme tout seul quand il a fini, ou après une minute sans travail : aucun service ni aucune tâche ne reste avec des droits d’administrateur.
Si l’invite de Windows vous fait saisir le mot de passe d’**un autre** compte, l’action n’est pas faite : ce programme ne répond
qu’au compte qui a ouvert Spacewise.

### Outils externes et autorisations

Certains nettoyages utilisent un programme officiel (par exemple npm, pip ou uv). Spacewise l’exécute avec des arguments fixes, sans passer
par un shell, et le **vérifie** d’abord (signature et version) :

- **Outil vérifié** : il s’exécute normalement.
- **Demande votre autorisation** : le programme a l’air authentique mais n’est pas une version que l’application connaît. Le nettoyage reste de côté tant que vous
  ne cliquez pas sur **Autoriser…** et ne confirmez pas dans la boîte de dialogue de Windows. L’autorisation ne couvre que ce fichier précis, et vous pouvez la retirer dans
  **Paramètres → Ce qui est nettoyé → Outils autorisés**.
- **Non fiable ou non vérifié** : il ne s’exécute jamais. Cela arrive si la signature n’est pas valide, si l’éditeur n’est pas celui
  attendu, ou si les fichiers ne correspondent pas à la version connue.

Trois cas qui méritent d’être compris :

- **`cargo-cache` installé avec `cargo install`** demande toujours l’autorisation. C’est normal : il est compilé sur votre machine,
  sans signature ni empreinte publiée que Spacewise pourrait connaître à l’avance. Dans les nettoyages planifiés, qui s’exécutent sans personne
  devant l’écran, il est ignoré.
- **Shims de Corepack.** Si `pnpm` ou `yarn` sont des enveloppes (shims) installées par corepack, Spacewise ne lance pas corepack : il
  cherche le vrai paquet dans le cache de corepack et vérifie celui-là.
- **Révocation non vérifiée.** La signature semble valide, mais Spacewise n’a pas pu savoir si le certificat avait été révoqué
  (il ne regarde que le cache local de Windows, sans se connecter). Il demande aussi votre autorisation dans ce cas.

### Historique

**Historique** montre comment le disque s’est rempli et chaque nettoyage. Un graphique en haut, avec une colonne par nettoyage, distingue ce qui est déjà libre (vert) de ce qui est allé dans la Corbeille
(bleu) : choisissez-en une pour l’ouvrir. À l’intérieur, chaque chose a sa barre, la plus grande en premier, avec ce qui a été nettoyé, ce qui ne l’a pas été et pourquoi. Chaque barre
s’ouvre pour montrer ses chemins. Les dossiers qui ont grossi ou rétréci sont dans le
[Résumé](#3-première-analyse-et-écran-résumé).

**Exporter le journal…** enregistre tout le journal dans un fichier.

Ce que Spacewise a déplacé dans la Corbeille se restaure comme n’importe quel fichier supprimé : cliquez sur **Ouvrir la Corbeille**, trouvez l’élément
et choisissez « Restaurer ». Si vous l’avez déjà vidée, ce n’est pas possible. Le journal se trouve dans votre dossier de données
(`<data>\operations\`, voir [la ligne de commande](#9-la-ligne-de-commande-spacewise-cli)) et change de fichier à 10 MB, avec au plus 5
fichiers.

## 6. Nettoyage planifié

Il se trouve dans **Nettoyage**, derrière le bouton **Planifier…**. **Spacewise ne reste pas ouvert** : Windows exécute le nettoyage à l’heure
choisie, uniquement avec votre compte et sans droits d’administrateur. Il faut la version installée, ou la version portable dans
les conditions expliquées dans [Version portable](#version-portable).

Une tâche concerne le disque choisi. Cliquez sur **Nouvelle tâche** et choisissez :

- la **Fréquence** (**Tous les jours** ou **Jours choisis**) et l’**Heure** ;
- le **Mode** : **Analyser et prévenir seulement** (ne déplace rien) ou **Nettoyer** (envoie les fichiers dans la Corbeille ; ce qu’un outil nettoie n’y va pas). Quand
  vous enregistrez une tâche qui nettoie, Windows vous demande de la confirmer dans une fenêtre à part, à chaque enregistrement ;
- **Ce qu’il peut nettoyer**, parmi les éléments sûrs. Vous devez avoir analysé le disque d’abord. Les éléments qui utilisent un outil externe ne s’exécutent
  que s’il est vérifié à ce moment-là.

À l’enregistrement, la tâche **approuve ce que l’aperçu montre à ce moment-là**. À l’exécution, elle ne nettoie que cela : tout ce qui est
nouveau ou dans un autre dossier est ignoré et signalé. Vous pouvez **Modifier** ou **Supprimer** une tâche.

**S’il est sur le point de déplacer trop de choses.** Un nettoyage sur le point de déplacer bien plus que d’habitude est ignoré. Sous **Régler**, vous
réglez le **nombre de fois la quantité habituelle** permis, le **minimum en GB** et les **nettoyages de référence**. Il n’est
ignoré que si les deux conditions se réunissent : il dépasse ce nombre de fois et aussi le minimum.

**Dernier résultat.** Chaque tâche montre sa **Dernière exécution**, avec ce qui a été déplacé dans la Corbeille ou ce qui pouvait être libéré, et la
raison si elle n’a pas été faite. Si un dossier était utilisé et n’a été nettoyé qu’en partie, elle compte ce qui a réellement été déplacé. Quand vous
ouvrez l’application, un avis montre le résultat que vous n’avez pas encore vu.

## 7. Paramètres

Tout est sur un seul écran. Les liens à gauche vous mènent à chaque groupe.

**Général**

- **Langue** : Español, English, Português (Brésil), Français ou Italiano. La première fois, elle utilise celle de Windows, ou l’anglais si elle n’est pas dans la liste.
- **Thème** : Système (par défaut, suit le mode clair ou sombre de Windows), Clair ou Sombre.
- **Couleur d’accentuation** : celle des liens, de ce qui est sélectionné et de la teinte de toute la fenêtre. Ce peut être le vert de Spacewise ou celle que vous avez dans Windows.
- **Arrière-plan de la fenêtre** : **Uni**, **Mica** ou **Acrylique**. Mica reprend les couleurs de votre fond d’écran et acrylique
  montre un flou de ce qui se trouve derrière, dans la barre latérale et la barre de titre ; le contenu reste sur un fond uni, pour se lire bien. Ils demandent Windows 11 22H2 et les
  effets de transparence de Windows activés ; sinon, l’arrière-plan uni reste et l’application dit pourquoi.
- **Motifs en plus de la couleur** : ajoute des rayures et des points aux barres et à la carte, pour pouvoir les distinguer sans compter
  sur la couleur. Avec un thème de contraste de Windows, ils sont toujours activés.

**Ce qui est nettoyé**

- **Dossiers à ne pas toucher** : ils sont mesurés, mais Spacewise ne propose jamais de les nettoyer et ne les supprime pas.
- **Outils autorisés** : les programmes à qui vous avez donné l’autorisation, avec **Retirer l’autorisation**.
- **Nettoyage planifié** : un lien vers son écran, dans Nettoyage.

Les dossiers de projets et de Steam sont détectés tout seuls. Si Steam ou vos outils de développement sont installés et que leur dossier
est introuvable, **Nettoyage** le dit avec un bouton **Choisir un dossier**.

**Confidentialité**

- **Envoyer les rapports d’erreur** : **Demander**, **Toujours** ou **Jamais**, et ce qui est envoyé. Voir
  [Confidentialité](privacy.en.md#error-reports).
- **Rechercher les mises à jour à l’ouverture de l’application** : voir [Mises à jour](#8-mises-à-jour).

**Avancé**

- **Taille affichée** : « Sur le disque » (ce que cela occupe vraiment) ou « Logique » (la somme des octets de chaque fichier).
- **Mode expert** : permet d’envoyer dans la Corbeille, depuis Explorer, des dossiers personnels normalement protégés (Documents,
  Images, Téléchargements…). Chaque envoi redemande confirmation, et il se désactive à la fermeture de l’application.
- **Analyses enregistrées** : combien il y en a et combien elles occupent, avec **Supprimer les analyses…**. Cela ne touche à rien sur vos disques.
- **Supprimer les données locales…** : supprime les préférences, les dossiers à ne pas toucher, les autorisations, les analyses enregistrées, l’historique et
  le journal des opérations. Cela retire aussi les tâches planifiées de Spacewise dans Windows ; pour la version portable, seulement
  celles qui exécutent cette même copie. Cela **ne supprime pas**
  ce que vous avez déjà envoyé dans la Corbeille et ne désinstalle pas le programme.

## 8. Mises à jour

Dans les Paramètres, « Rechercher les mises à jour à l’ouverture de l’application » est activé ou désactivé comme vous voulez, et **Vérifier maintenant** vérifie tout de suite. Quand
c’est désactivé, l’application ne cherche rien toute seule. **Rien n’est jamais installé sans votre confirmation** : s’il y a une nouvelle
version, vous voyez les nouveautés et vous choisissez **Installer** ou **Pas maintenant**. Chaque mise à jour est signée et l’application rejette toute mise à jour qui ne
correspond pas.

La version portable peut télécharger la nouvelle et l’appliquer à la prochaine ouverture de Spacewise, aussi seulement si vous confirmez (voir
[Version portable](#version-portable)).

## 9. La ligne de commande (spacewise-cli)

`spacewise-cli.exe` est la version console du moteur. Elle s’adresse aux personnes qui veulent l’utiliser depuis un script ou une
fenêtre PowerShell ; sinon, vous pouvez l’ignorer.

**Comment la lancer.** C’est un programme du sous-système `windows`, donc depuis `cmd.exe` ou PowerShell il **n’attend pas et n’affiche pas
de façon fiable**. Depuis une console, lancez-la ainsi :

```bat
start /wait spacewise-cli.exe <subcommand>
```

Tapez `spacewise-cli --help` (ou `spacewise-cli <command> --help`) pour voir l’aide.

| Commande | Ce qu’elle fait |
| --- | --- |
| `spacewise-cli scan C:` | Analyse un disque ou un dossier, en lecture seule. Écrit un rapport JSON. `--top 10` change le nombre de gros éléments listés (20 par défaut). |
| `spacewise-cli plan C:` | Analyse et enregistre un plan de nettoyage avec les candidats sûrs. Donne un identifiant de plan. |
| `spacewise-cli clean <plan-id>` | Exécute ce plan enregistré (vers la Corbeille). Avec `--dry-run`, elle compte seulement ce qu’elle ferait, sans rien toucher. |
| `spacewise-cli clean --task <id>` | Exécute une tâche planifiée. C’est ce que Windows lance ; vous ne l’utilisez normalement pas. |
| `spacewise-cli bench <drive>` | Mesure une analyse complète, en lecture seule. **Affiche son résultat en JSON** quand elle est rattachée à la console. |
| `spacewise-cli wait-idle` | Attend qu’aucun autre `spacewise-cli` ne s’exécute (`--timeout <seconds>`, 60 par défaut ; `--kill-on-timeout` met fin à ces processus à l’expiration du délai). L’installeur l’utilise. |
| `spacewise-cli tasks remove-all` | Supprime les tâches planifiées de cette copie de Spacewise (celles d’une copie portable restent). Le désinstalleur l’utilise. Version installée seulement : la version portable la refuse. |
| `spacewise-cli data clear --yes` | Supprime ce que l’application conserve (paramètres, historique, journal et analyses). Le désinstalleur l’utilise quand vous cochez la case de suppression des données. Version installée seulement : la version portable la refuse. |

Exemple de nettoyage manuel, simulé d’abord :

```powershell
spacewise-cli plan C:
spacewise-cli clean <plan-id> --dry-run
spacewise-cli clean <plan-id>
```

Codes de sortie : 0 tout va bien, 1 erreur, 2 mauvaise utilisation (rien n’a été touché), 5 un autre nettoyage est en cours.

`wait-idle` utilise d’autres codes : **0** elle est devenue libre (rien n’a eu besoin d’être arrêté), **3** le délai a expiré et les
processus qui la retenaient ont été arrêtés, **4** le délai a expiré et elle n’a pas pu être libérée (l’installeur interrompt la
mise à jour avec un message).

Le journal des problèmes de la CLI se trouve dans `<data>\logs\spacewise-cli.log`, où `<data>` est
`C:\Users\usuario\AppData\Local\Spacewise` (installée, ou portable sans fichier `portable`) ou le dossier `data`
à côté du programme (portable avec un fichier `portable`). Les opérations
de nettoyage sont consignées dans `<data>\operations\`.

## 10. Confidentialité, problèmes et rapports

**Confidentialité.** Aucune télémétrie. Les seules choses qui quittent votre ordinateur sont la recherche de mises à jour, qui peut être désactivée, et un
rapport d’erreur si vous l’autorisez. Tout le reste reste sur votre PC. Détails dans [Confidentialité](privacy.en.md).

**Si Spacewise plante**, à la prochaine ouverture (ou tout de suite, s’il est encore ouvert), un avis vous le dit et demande s’il faut
envoyer l’erreur pour qu’elle soit corrigée : **Ne jamais envoyer**, **Seulement cette fois** ou **Toujours envoyer**. **Voir tout ce qui est envoyé**
montre le texte exact. Il ne contient ni chemins, ni noms de fichiers, ni votre identité, et il est publié sur la page de Spacewise sur GitHub.
Fermer l’avis sans choisir n’envoie rien.

**Dépannage**

- **L’antivirus se plaint ou bloque quelque chose.** Spacewise déplace des fichiers et utilise un installeur sans signature
  payante, et certains antivirus s’en méfient. Vérifiez l’empreinte de votre téléchargement avec le
  [guide de signature](signing.en.md) et, si elle correspond, ajoutez le dossier du programme aux exceptions de votre antivirus.
- **Avis du cloud.** Les fichiers OneDrive ou d’autres fichiers du cloud qui ne sont pas téléchargés comptent pour 0 octet local, et Spacewise
  n’y touche pas et ne les télécharge pas. Libérer de l’espace sur ces fichiers se fait depuis le programme du cloud lui-même.
- **La version portable ne démarre pas.** C’est presque toujours parce qu’elle ne peut pas écrire dans son dossier `data`. Déplacez-la dans un
  dossier de votre profil, comme `C:\Users\usuario\Apps\Spacewise`.
- **« Un autre nettoyage est en cours. »** Un seul nettoyage peut s’exécuter à la fois ; attendez qu’il se termine.

**Signaler un bug ou proposer une idée.** Dans **À propos**, **Signaler un problème** et **Proposer une idée** ouvrent GitHub avec le formulaire
déjà commencé ; il vous faut un compte. Vous pouvez aussi ouvrir un ticket à la main dans [GitHub Issues de `ZahiriNatZuke/spacewise`](https://github.com/ZahiriNatZuke/spacewise/issues).
Dites ce que vous faisiez, ce que vous attendiez et ce qui s’est passé, sans chemins ni données personnelles. Si le problème est de
**sécurité**, ne le publiez pas : utilisez les GitHub Security Advisories comme l’explique [SECURITY.md](../SECURITY.md).
