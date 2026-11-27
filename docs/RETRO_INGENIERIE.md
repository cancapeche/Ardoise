# Rétro-ingénierie : comment fonctionne un deck tracker Hearthstone

Notes d'analyse ayant servi à concevoir Ardoise. Sources étudiées :

- **Hearthstone Deck Tracker (HDT)**, code source public de HearthSim (C# / WPF), inventorié avec
  [REA](https://github.com/morluto/rea) (`rea import-reference-source`, 3 114 entrées, 2 895 fichiers C#/YAML/Markdown)
  puis lu module par module. Les binaires publiés (HDT.exe, HearthMirror.dll) n'étaient pas téléchargeables
  depuis l'environnement d'analyse ; l'analyse .NET de REA (`inspect-managed-members`) pourra être lancée
  sur une installation locale si besoin.
- **python-hslog** (parseur de journaux de HearthSim) et le jeu de journaux de test `hsreplay-test-data`
  (≈ 60 parties réelles de 2015 à 2025 : classé, arène, champs de bataille, mercenaires, spectateur…).
- **hsdata** : export du `CardDefs.xml` du client (patch 37.0, build 255130).

Aucune ligne de code, aucun logo ni élément graphique de HDT/HSReplay n'a été repris : seul le
*fonctionnement* (formats de fichiers du jeu) a été étudié, puis réimplémenté en Rust.

## 1. Activer les journaux du jeu

Le client n'écrit ses journaux que si `%LOCALAPPDATA%\Blizzard\Hearthstone\log.config` le demande
(HDT : `Utility/LogConfig/LogConfigConstants.cs`). Sections nécessaires :

```ini
[Power]
LogLevel=1
FilePrinting=true
Verbose=true      ; indispensable : sans lui les tags des entités ne sont pas écrits
[Decks]
LogLevel=1
FilePrinting=true
[LoadingScreen]
LogLevel=1
FilePrinting=true
```

Un client lancé avec `-uid <produit>` (PTR…) lit `…\Hearthstone\<produit>\log.config`.
Il faut **relancer le jeu** après modification.

## 2. Où sont les journaux

`<installation>\Logs\Hearthstone_AAAA_MM_JJ_HH_MM_SS\Power.log` (un dossier par lancement).
HDT (`HearthWatcher/LogReader/LogFileWatcher.cs`) prend le sous-dossier le plus récent, tente de
déplacer un fichier pour savoir s'il est verrouillé (= session active), puis lit le fichier par
décalage d'octets toutes les 100 ms. Ardoise fait pareil, sans l'astuce du verrou : le nom du
dossier contient l'horodatage, le tri alphabétique suffit.

Format d'une ligne : `D 10:48:03.7428683 GameState.DebugPrintPower() -     TAG_CHANGE Entity=2 tag=ZONE value=HAND`

## 3. Deux flux dans Power.log

| Préfixe | Rôle |
|---|---|
| `GameState.DebugPrintPower` | état côté serveur, en avance sur l'écran |
| `PowerTaskList.DebugPrintPower` | même contenu, rejoué au rythme des animations |
| `GameState.DebugPrintGame` | métadonnées : `BuildNumber`, `GameType=GT_RANKED`, `FormatType=FT_STANDARD`, `PlayerID=1, PlayerName=Pseudo#1234` |

HDT ne consomme que `PowerTaskList` (pour ne pas révéler une pioche avant l'animation) et lit
`DebugPrintGame` pour les noms. Ardoise : `PowerTaskList` dès qu'il apparaît, sinon `GameState`
(certains journaux n'ont que ce dernier).

## 4. Le modèle : entités + tags

Tout est une entité numérotée : partie (`GameEntity`, id 1), joueurs (2, 3), puis chaque carte.
Les messages à gérer (`LogReader/LogConstants.cs` de HDT, `tokens.py` de hslog) :

| Message | Effet |
|---|---|
| `CREATE_GAME` | nouvelle partie |
| `GameEntity EntityID=1` / `Player EntityID=2 PlayerID=1 GameAccountId=[hi=… lo=…]` | entités fixes |
| `FULL_ENTITY - Creating ID=4 CardID=` (ancien : `Updating [...] CardID=`) | création ; suivie de lignes `tag=X value=Y` |
| `SHOW_ENTITY - Updating Entity=… CardID=XXX` | révélation d'une carte |
| `HIDE_ENTITY - Entity=… tag=ZONE value=DECK` | carte cachée de nouveau |
| `CHANGE_ENTITY - Updating Entity=… CardID=` | transformation |
| `TAG_CHANGE Entity=… tag=ZONE value=HAND [DEF CHANGE]` | modification d'un tag |
| `BLOCK_START BlockType=PLAY Entity=…` / `BLOCK_END` | contexte (jouer, déclencheur, attaque…) |

Une entité peut être écrite `4`, `[entityName=Boule de feu id=4 zone=HAND zonePos=1 cardId=CS2_029 player=1]`,
`GameEntity`, un pseudo `Pseudo#1234`, ou `UNKNOWN HUMAN PLAYER` (nom de l'adversaire masqué en début de partie :
on l'attribue au seul joueur encore sans nom).

Les valeurs sont des entiers ou des noms d'énumérations (`ZONE` : PLAY=1, DECK=2, HAND=3, GRAVEYARD=4,
REMOVEDFROMGAME=5, SETASIDE=6, SECRET=7 ; `PLAYSTATE` : WON=4, LOST=5, TIED=6, CONCEDED=8 ; etc.).

HDT met en file les tags lus *dans* un bloc FULL/SHOW_ENTITY et ne déclenche leurs actions qu'à la ligne
suivante (`TagChangeHandler.InvokeQueuedActions`) : le CardID et le contrôleur sont alors connus.
Ardoise fait de même (`pending_zone`).

## 5. Transformer les changements de ZONE en événements

C'est le cœur du tracker (`TagChangeActions.ZoneChangeFrom*` chez HDT) :

| De → vers | Événement |
|---|---|
| DECK → HAND | pioche |
| HAND → PLAY dans un bloc `PLAY` | carte jouée |
| HAND → SECRET | secret joué |
| HAND → DECK avant `MULLIGAN_STATE=DONE` | renvoyée au mulligan, sinon remise dans le deck |
| HAND → GRAVEYARD/SETASIDE hors bloc PLAY | défausse |
| DECK → PLAY / GRAVEYARD / SETASIDE | invoquée depuis le deck / brûlée / retirée |
| INVALID → HAND/DECK après la mise en place | carte générée / mélangée |
| PLAY → HAND | renvoyée en main (la carte devient connue dans la main adverse) |

**Deck restant** = liste de départ − cartes *du deck de départ* (entités créées en zone DECK pendant
la mise en place) qui ne sont plus en zone DECK, + cartes connues ajoutées au deck en cours de partie.

## 6. Qui est le joueur local ?

HDT l'obtient par lecture mémoire du client (`HearthMirror`, `GameV2.cs : Player.Id = matchInfo.LocalPlayer.Id`).
Ardoise s'en passe (100 % journaux, aucune lecture de mémoire) : le premier `SHOW_ENTITY` de la partie
révèle toujours une carte de la main de départ du joueur local (heuristique de hslog, `export.py`).
Pour les anciens journaux, une carte créée avec son CardID dans le deck/la main pendant la mise en place
fait foi. Validé sur tous les journaux de test hors mode spectateur et puzzles.

**Correctif v0.9** : l'heuristique du premier `SHOW_ENTITY` se trompe quand un effet de début de partie
révèle d'abord une carte *adverse* (ex. Briseuse d'âme Azalina, `JAIL_430`) — 5 parties sur 23 le
26/10/2026, avec pour effet des listes inversées (dont la fenêtre « Surpioche · Godfrey » affichée côté
adversaire). Désormais, `DebugPrintGame` fait foi : en classé, seul notre pseudo est écrit
(`PlayerName=Pseudo#1234`), celui de l'adversaire vaut `UNKNOWN HUMAN PLAYER`. Un nom visible + un nom
masqué désignent le joueur local et l'emportent sur le `SHOW_ENTITY` ; l'heuristique ne sert plus que si
les deux noms sont visibles (anciens journaux). Rejoué : 23/23 parties correctes.

## 7. Quel deck est joué ?

HDT le lit aussi en mémoire. Alternative purement journaux : `Decks.log` contient, au lancement d'une
recherche, `Finding Game With Deck:` suivi de `### Nom`, `# Deck ID: n` et du **code de deck**,
ainsi que la liste des decks de la collection (`Deck Contents Received:`). Ardoise s'en sert pour
choisir et importer les decks automatiquement ; l'import manuel d'un code reste possible.

## 8. Codes de deck

Base64 de : `0x00`, varint version (1), varint format, héros (`n` + dbfIds), puis cartes ×1, ×2, ×n
(dbfId, quantité), puis éventuellement `0x01` + « sideboards » (cartes attachées, ex. Zilliax/E.T.C.).
Le dbfId est l'attribut `ID` des entités de `CardDefs.xml`.

## 9. Fin de partie et résultat

`TAG_CHANGE Entity=GameEntity tag=STATE value=COMPLETE` ; le résultat est le `PLAYSTATE` de l'entité
joueur locale. Le joueur qui commence porte `FIRST_PLAYER=1`. Le tour courant est le tag `TURN` de
`GameEntity` (tour de joueur = ⌈TURN/2⌉).

## 10. Deuxième passe REA (v0.3) : options d'overlay

Nouvel inventaire du code source public de HDT avec REA (`rea import-reference-source`, 3 118 entrées,
commit `4725382`), puis lecture ciblée des modules ci-dessous. Comme pour la v0.1, seul le
*fonctionnement* a été étudié ; rien n'est copié (ni code, ni textes, ni images).

### Emplacements à l'écran

HDT exprime chaque position en pourcentage de la zone cliente du jeu (`Config.cs`), et passe les
abscisses du plateau par `Helper.GetScaledXPos(x, largeur, ratio)` = `largeur·ratio·x + largeur·(1−ratio)/2`
avec `ratio = (4/3)/(largeur/hauteur)` : le jeu dessine son plateau en 4:3 centré.

| Élément | Position par défaut (x ; y) |
|---|---|
| Liste du joueur | bord droit à 99,5 % ; haut à 2 % ; hauteur max 88 % |
| Liste adverse | gauche à 0,5 % ; haut à 12,5 % ; hauteur max 72 % |
| Chrono | 72 % ; 44,5 % (pas d'échelle 4:3) |
| Secrets | 15 % ; 5 % |
| Attaque du plateau | 25,5 %* ; 67,62 % (joueur) / 22,39 % (adversaire) |
| Compteurs | 67,7 %* ; 68,4 % (joueur) / bas du bloc à 29,4 % (adversaire) |
| Effets actifs | 66,2 %* ; 71,6 % (joueur) / bas du bloc à 26,2 % (adversaire) |
| PV / mana / main max | 75,2 %* ; 95,6 % (joueur) / 72,2 %* ; 0,3 % (adversaire) |
| Âge et marques des cartes adverses | au-dessus de chaque carte, en arc de cercle (~37 %* à 60 %*, 0,5 % à 6 %) |
| Ordre d'arrivée | sur chaque serviteur : plateau joueur à 47 %, adversaire à 29,7 %, largeur d'un serviteur 9 %* |

(* : abscisse dans le plateau 4:3.) Ardoise pose une couche transparente exactement sur la fenêtre du jeu
(Win32 : `FindWindow("UnityWndClass", "Hearthstone")` + `GetClientRect`/`ClientToScreen`), qui laisse
toujours passer les clics, et y dessine ces éléments aux mêmes endroits. Les deux listes restent des
fenêtres à part, déplaçables.

### Effets actifs

HDT tient une liste d'environ 150 enchantements connus (`Hearthstone/EffectSystem/Effects/<Classe>/…`),
ajoutés quand un enchantement entre en jeu et retirés quand il quitte le jeu (`GameEventHandler`).
Ardoise fait plus simple et générique : tout enchantement en zone PLAY dont `ATTACHED` désigne l'entité
joueur ou son héros (une seule ligne par carte), avec la carte qui l'a créé.

### Marques et âge des cartes en main

`Enums/CardMark.cs` : Pièce, renvoyée en main, reçue au mulligan, créée, piochée par une carte, gardée,
forgée… L'âge est le tour d'arrivée en main. Ardoise : `c`, `R`, `M`, `C`, `D` (piochée dans un bloc dont la
source est une carte), `K` (gardée au mulligan), et l'âge converti en tour *du joueur adverse*.

### Ordre d'arrivée sur le plateau

`Controls/Overlay/BoardOrder/BoardOrderRanker.cs` : chaque entité reçoit un numéro croissant quand elle
entre en jeu ; on numérote ensuite de 1 à n tout ce qui est sur le plateau (serviteurs des deux camps et
armes). Ardoise : compteur global sur les passages en zone PLAY des serviteurs, armes et lieux.

### Cartes en haut / en bas du deck

HDT attribue un `DeckIndex` (positif = haut, négatif = bas) selon des cartes précises (Draguer,
Surplanificateur…). Ardoise déduit la position du texte de la carte source du bloc qui a placé la carte
dans le deck (« top of your deck », « bottom of your deck », mot-clé Draguer).

### Probabilités de pioche

`OverlayWindow.DeckLists.cs` : 1/deck et 2/deck pour la prochaine pioche ; pour l'adversaire, probabilité
qu'une carte soit en main au prochain tour = loi hypergéométrique sur (deck + main − Pièce) avec main + 1
tirages. Même calcul dans Ardoise (`tracker::draw_probability`).

### Secrets possibles

HDT code les règles d'élimination secret par secret. Ardoise classe chaque secret d'après son texte
anglais (joue un serviteur, lance un sort, attaque, mort d'un serviteur, dégâts au héros, pouvoir
héroïque, fin de tour) et élimine les candidats déclenchés par tes actions depuis la pose du secret.
La liste des extensions Standard vient de `python-hearthstone` (`STANDARD_SETS`, année 2026).

## 11. Rang classé

Le rang n'apparaît dans aucun journal texte (HDT le lit en mémoire). Ardoise le fait saisir une fois par
saison puis le suit : +1 étoile par victoire (séries : +1 bonus dès la 3e victoire d'affilée jusqu'à
Diamant 5, désactivable), −1 par défaite, paliers aux rangs 10 et 5 de chaque ligue, 3 étoiles par rang.

**Temps jusqu'à la Légende** : marche aléatoire (probabilité de victoire p) avec barrière réfléchissante
au palier atteint, résolue exactement : depuis un palier `t_f = 1/p`, puis `t_k = (1 + (1−p)·t_{k−1})/p`
pour chaque étoile ; somme jusqu'au palier suivant, et ainsi de suite jusqu'à la Légende. Temps =
parties × durée moyenne des parties du deck (horodatages du journal). Le winrate est celui du deck en
classé dans le format si au moins N parties (10 par défaut), sinon toutes ses parties, lissé vers 50 %
avec 4 parties fictives. Le bonus de début de saison est ignoré (il est déjà dans le rang saisi).

**Séries de victoires (v0.5)** : la marche aléatoire simple ne suffit plus, l'état devient
(étoiles, victoires d'affilée 0/1/2+). Le palier ne dépend que des étoiles actuelles (on ne descend jamais
sous le palier atteint), donc la chaîne reste markovienne. On résout `E = 1 + p·E(victoire) + q·E(défaite)`
exactement, segment par segment entre deux paliers, du haut vers le bas : une défaite reste dans le
segment, une victoire y reste ou monte dans un segment déjà calculé (45 inconnues par segment, pivot de
Gauss). Point de départ : la série en cours. Vérifié contre une simulation (écart < 4 %).

## 12. Cartes adverses, surpioche, C'Thun (v0.4 → v0.6)

- **Cartes jouées par l'adversaire (v0.6)** : la devinette du deck adverse (archétypes / versions, v0.4)
  a été retirée. À la place, chaque carte de son deck de départ (entité créée dans la zone DECK pendant la
  mise en place, donc jamais une carte générée) est retenue dès qu'on la voit : premier événement qui la
  révèle (jouée, secret, défaussée, invoquée / brûlée depuis le deck…), sinon sa carte actuelle hors du
  deck. Elle reste listée si elle retourne dans le deck ou est transformée (`CHANGE_ENTITY`) ; avant, la
  liste ne regardait que les cartes hors du deck à l'instant présent et les « oubliait ».
- **Surpioche sans perte — Godfrey, le traître (v0.7, corrigé)** : l'hypothèse de la v0.4 (la carte passe
  de DECK à SETASIDE) était fausse. Fonctionnement relevé dans HDT (`PowerHandler.cs`, `Player.GodfreyCards`,
  section « Overdrawn » sous chaque liste) puis vérifié dans de vrais `Power.log` d'octobre 2026 :
  1. Godfrey pose en début de partie l'enchantement **Atlas de Godfrey** (`JAIL_509e`).
  2. Surpioche : la carte est brûlée normalement (DECK → GRAVEYARD, `META_DATA - Meta=BURNED_CARD`).
  3. Dans un bloc `TRIGGER` de l'Atlas (`TriggerKeyword=TRIGGER_VISUAL`), deux entités sont créées en
     SETASIDE avec `CREATOR` = l'Atlas : la **copie en réserve** (`COPIED_FROM_ENTITY_ID` = carte brûlée ;
     cachée chez l'adversaire) et une **copie d'affichage** révélée (`COPIED_FROM_ENTITY_ID` = la copie en
     réserve), qui donne l'identité de la carte même chez l'adversaire.
  4. Dès qu'il y a de la place, un autre bloc de l'Atlas attache à la copie en réserve un enchantement
     (`GBL_003e`, −1 cristal), joue `SUB_SPELL_START - SpellPrefabGUID=JAILFX_Godfrey_CardsInHand_OverrideSpawn
     Source=<copie>` et la passe de SETASIDE à HAND. La copie d'affichage reste en SETASIDE.
  Ardoise liste donc, par joueur, les entités créées par l'Atlas, en SETASIDE, qui ne sont ni une copie
  d'affichage ni un enchantement, avec un coût réduit de 1. Le créateur est lu dans le tag `CREATOR`
  (le jeu renvoie tout l'état avec des `FULL_ENTITY - Updating` sans bloc après une reconnexion).
  Rejoué sur trois sessions de jeu réelles : la liste se remplit et se vide exactement aux surpioches
  et aux retours en main, pour soi comme pour un adversaire qui joue Godfrey.
- **C'Thun, l'Œil de l'Empire** : capacités BE_013t1 à t4 (t6 = variante de t3). Une capacité est
  comptée quand elle est la source d'un bloc (POWER/PLAY…) ou passe en jeu / au cimetière ; les options
  non choisies restent de côté. La détection n'étant pas parfaite, chaque capacité se coche / décoche
  au clic (v0.6) ; le choix manuel l'emporte et est oublié à la partie suivante.
- **Import des anciens journaux** : chaque dossier `Logs/Hearthstone_*` encore présent est rejoué
  (Power.log et Decks.log fusionnés par horodatage) ; les parties déjà connues sont ignorées.

## 12 bis. Quand afficher un compteur (v0.8)

HDT n'affiche un compteur que si une carte liée est dans le deck du joueur ou a été jouée par
l'adversaire (`CounterSystem` : chaque compteur déclare ses cartes liées). Ardoise fait pareil, en lisant le
texte anglais des cartes plutôt qu'une liste figée :

| Compteur | Affiché si… |
|---|---|
| Sorts lancés | une carte parle de « spell … cast this game / you've cast » |
| Fatigue | deck ≤ 3 cartes, ou une carte parle de « Fatigue » |
| Surpioche | au moins une carte brûlée, Godfrey, ou « overdraw » / « hand is full » |
| Cadavres | au moins un cadavre, ou une carte parle de « Corpse » |
| Panneau C'Thun | une carte liée à C'Thun, ou une capacité déjà déclenchée |

Cartes prises en compte : pour soi, la liste du deck et ses cartes connues (main, jeu, cimetière) ; pour
l'adversaire, uniquement ce qu'il a joué ou révélé (jeu, cimetière, secrets) — jamais la zone « de côté »
(choix de Découverte, options de C'Thun, copies d'affichage de Godfrey), source des faux positifs.
L'attaque du plateau n'apparaît plus que dans le badge rond (le doublon dans la rangée de compteurs est
retiré), et les totaux de dégâts infligés / subis sont supprimés.

## 13. Ce qu'Ardoise ne fait volontairement pas

- Pas de lecture de mémoire du processus (HearthMirror) ni d'injection : uniquement des fichiers texte
  que le jeu écrit lui-même.
- Aucun envoi de données (pas de téléversement de replays, pas de télémétrie). Seul accès réseau :
  le téléchargement unique des images de cartes (désactivable).
- Pas de reprise des visuels, logos, noms ou thèmes de HDT/HSReplay.

## Pistes pour la suite

Champs de bataille (tavernes, combats), arène (choix de draft via `Arena.log`), graphique de winrate dans
le temps, export/import de l'historique, effets actifs plus fins (durées « ce tour »).
