# Ardoise

Deck tracker Hearthstone **100 % local et fait maison**, écrit en Rust.

Ardoise lit uniquement les journaux texte que le jeu écrit lui-même (`Power.log`, `Decks.log`).
Pas de lecture de mémoire, pas de compte, rien n'est envoyé sur Internet.

## Télécharger

**[Dernière version (installateur Windows)](https://github.com/cancapeche/ardoise/releases/latest)** :
prendre `Ardoise-Setup-X.Y.Z.exe` dans *Assets*, le lancer, puis relancer Hearthstone une fois.
Ardoise démarre vierge : decks et historique se remplissent avec vos propres parties.

## Fonctionnalités (v0.8)

- **Overlay « mon deck »** (en haut à droite du jeu) avec les **images des cartes** (grisées quand la carte
  n'est plus dans le deck), probabilité de pioche, cartes ajoutées en cours de partie, cartes créées en main,
  dernière carte piochée et cartes en main surlignées, cartes connues **en haut / en bas du deck**,
  **cartes annexes** (groupe d'E.T.C.…). Blocs réordonnables : nom du deck, bilan, haut du deck, liste,
  bas du deck, annexes, main/deck, chances de pioche, **objectif Légende**.
- **Overlay adversaire** (à gauche) : main (tour d'arrivée, mulligan…), cartes jouées, cartes créées jouées,
  cartes brûlées signalées, bilan contre sa classe, chances de pioche ; deck adverse renseignable par code.
- **Compteur de tours de chaque joueur** dans l'en-tête de chaque overlay.
- **Cartes jouées par l'adversaire retenues** pour toute la partie : une carte de son deck vue une fois
  reste dans la liste même si elle retourne ensuite dans son deck (mélangée, renvoyée) ou est transformée.
- **Cartes créées** signalées par une icône cadeau : au survol, aperçu de la carte qui l'a créée
  (listes, main adverse).
- **Fenêtres « Surpioche · Godfrey »** (la tienne et celle de l'adversaire) : avec Godfrey, le traître, les
  cartes surpiochées sont gardées de côté et reviennent en main dès qu'il y a de la place, en coûtant 1 de
  moins. Chaque fenêtre liste ces cartes (coût déjà réduit) ; elle se colle à la liste du deck, la suit, se
  déplace à la souris et disparaît quand elle est vide.
- **Capacités de C'Thun** (seulement si une carte liée à C'Thun est dans ton deck, ou a été jouée par
  l'adversaire) déjà déclenchées, dans de petites fenêtres à côté des compteurs ; un clic sur
  une capacité la coche ou la décoche à la main (même overlay verrouillé), pour la partie en cours.
- Listes : « ×2 », « ×3 »… seulement à partir de 2 exemplaires ; image en noir et blanc quand il n'en
  reste plus.
- **Import des anciens journaux** du jeu (au premier lancement puis à la demande) pour remplir
  l'historique, les statistiques et le guide de mulligan ; le guide de mulligan se
  replie sur toutes les parties de la classe quand un deck a peu de données.
- **Couche « plateau »** posée sur la fenêtre du jeu, qui laisse passer les clics, avec chaque élément à
  l'emplacement habituel : âge et marques des cartes au-dessus de la main adverse, attaque du plateau près
  des héros, compteurs (PV ; fatigue, surpioche, sorts lancés, cadavres seulement si une carte du deck — ou jouée par
  l'adversaire — s'en sert), effets actifs,
  PV/mana/main maximum, chrono (temps du tour et temps total), **secrets possibles** (éliminés au fil de tes
  actions), numéro d'**ordre d'arrivée sur le plateau**, **guide de mulligan**.
- **Aperçu de la carte** au survol d'une ligne (image, texte d'ambiance, cartes liées, cartes en synergie
  surlignées dans le deck) ; texte d'ambiance au survol des cartes du plateau et de la main.
- **Classé** : rang saisi une fois par saison puis suivi automatiquement ; **temps de jeu estimé jusqu'à la
  Légende et jusqu'au prochain palier** d'après le winrate et la durée moyenne des parties de chaque deck,
  en comptant les séries de victoires (étoile bonus dès 3 victoires d'affilée jusqu'à Diamant 5, et la série
  en cours). Affiché dans l'onglet Classé, dans la liste « mon deck » et dans un petit panneau
  **« Objectif Légende »** posé sur le jeu (déplaçable comme le reste).
- **Guide de mulligan** et **statistiques par carte** (gardée, piochée, jouée, jamais piochée) calculés sur
  tes parties ; matchups par classe, en commençant / avec la pièce.
- Decks : import par code, détection automatique du deck choisi en jeu, import de la collection, courbe de mana.
- Historique local (SQLite, avec la durée des parties), statistiques globales.
- Réglages détaillés (affichage général, mulligan, mon deck, adversaire), masquage dans les menus, en
  spectateur ou quand le jeu n'est pas la fenêtre active. Noms de cartes en français ou en anglais.

Différence assumée avec HSReplay : le guide de mulligan et les statistiques sont calculés sur ton historique
local. Ils deviennent pertinents après une vingtaine de parties avec un deck.

Images : téléchargées une seule fois depuis la banque d'images communautaire HearthstoneJSON, puis gardées
dans `%APPDATA%\Ardoise\cache`. Désactivables dans Réglages.

## Nouveautés 0.17

- Lignes de cartes en pleines couleurs : l'illustration couvre toute la ligne (plus de bloc sombre après
  le coût), lignes toujours opaques ; contours des textes en quasi-noir (le noir pur est la couleur
  transparente des fenêtres et faisait des trous autour des lettres).
- Chrono, surpioche (Godfrey) et Secrets dans leurs propres fenêtres ; surpioche et Secrets seulement
  quand il y en a. Secrets possibles affichés avec leur image.
- Panneaux : seule limite de taille = celle donnée à la souris (jusqu'en bas de l'écran, sans recouvrir
  le bouton des options) ; le contenu grossit quand le panneau est élargi.
- C'Thun : « Domaine de C'Thun » (+2/+3) est maintenant coché automatiquement.
- Base de cartes : build 256589 (derniers équilibrages).
- 0.17.4 : pendant **Alt + étirer** le bas d'un panneau (hauteur maximale), un cadre bleu en pointillés
  montre jusqu'où le panneau pourra s'étendre ; il disparaît au relâchement.

## Nouveautés 0.16

- **Deux panneaux fusionnés** (mon deck à droite, adversaire à gauche) au lieu d'une dizaine de petites
  fenêtres : en-tête à la couleur de la classe, chrono, compteurs utiles (fatigue, surpioche, sorts
  lancés), bilan, objectif Légende, surpioche Godfrey, haut / bas du deck, liste, Secrets possibles,
  C'Thun. Sur le jeu ne restent que ce qui dépend d'un emplacement : dégâts possibles, âge des cartes
  adverses, ordre du plateau, guide de mulligan.
- **Haut / bas du deck révélés** (Draguer…), comme HDT (`EntityInfo.DeckIndex`) : les cartes montrées par
  des copies liées vont « en bas », la carte remise sur le dessus « en haut » ; un mélange les efface.
- **Surlignage des cartes liées** refait (HDT n'a qu'une liste écrite à la main) : seulement les
  références explicites du texte (« Draw a Secret », « Your Dragons cost… », « After you cast a Fire
  spell »…), plus de « même race / même école » implicite.
- **Compteur de dégâts** : seulement ce qui peut frapper le héros (pas les serviteurs arrivés ce tour sans
  Charge, donc pas la Ruée, ni gelés / « ne peut pas attaquer ») ; icône rouge à pointes « LÉTAL ! »
  quand ça suffit (pas de Provocation en face).
- **Mulligan** : au-dessus de chaque carte, en gros, le winrate quand la carte est dans la main de départ.
- Retirés : effets actifs, PV / cadavres / maximums, objectif Légende posé à gauche, cartes obtenues
  pendant la partie dans la liste du deck. Aperçu de carte à sa taille exacte, sur fond (plus de rectangle
  noir) ; bandeaux de cartes sans leur partie gauche sombre. Correction de la fenêtre qui « respire ».

## Installation (Windows) — le plus simple

Lancer **`Ardoise-Setup-0.17.4.exe`** : installation pour l'utilisateur courant (pas de droits administrateur),
raccourci sur le Bureau et dans le menu Démarrer (cochés par défaut), démarrage automatique avec Windows
(optionnel), configuration de `log.config`, désinstallation depuis *Paramètres > Applications*.
Les decks et l'historique (`%APPDATA%\Ardoise`) sont conservés à la désinstallation.

**Mises à jour** : déposer un `Ardoise-Setup-X.Y.Z.exe` plus récent dans `Téléchargements\ardoise\dist`
(ou le dossier choisi dans les Réglages). Le bouton **Mettre à jour** (barre du haut) l'installe sans
fenêtre et relance Ardoise ; avec « Mettre à jour automatiquement au démarrage » (activé par défaut),
c'est fait dès le lancement. Si une installation automatique échoue, elle n'est pas retentée pour la
même version (le bouton reste disponible).

L'installateur n'est pas signé : Windows SmartScreen peut afficher « Windows a protégé votre ordinateur »
→ *Informations complémentaires* → *Exécuter quand même*.

Reconstruire l'installateur (depuis Linux) : `installer/build-installer.sh`
(cible Rust `x86_64-pc-windows-gnu`, `mingw-w64`, `nsis`). Sous Windows, NSIS fonctionne aussi :
`makensis /DSRC_EXE=..\target\release\ardoise.exe installer\ardoise.nsi`.

## Compiler soi-même (Windows)

1. Installer Rust : <https://rustup.rs> (accepter l'installation des « Build Tools » Visual Studio proposée).
2. Dans ce dossier :
   ```
   cargo build --release
   ```
3. Lancer `target\release\ardoise.exe`.
4. Au premier lancement, Ardoise configure `log.config` : **relancer Hearthstone** une fois.
5. Mettre le jeu en mode **fenêtré ou plein écran fenêtré** (un overlay ne peut pas s'afficher
   au-dessus du plein écran exclusif).

Une compilation automatique est aussi prévue via GitHub Actions (`.github/workflows/build.yml`) :
pousser le dépôt sur GitHub produit un `ardoise.exe` téléchargeable dans l'onglet *Actions*.

## Utilisation

- Onglet **Réglages** : vérifier le dossier d'installation (détecté automatiquement), régler les overlays
  avec « Aperçu hors partie », puis **Verrouiller**. Tous les éléments se placent d'eux-mêmes sur la
  fenêtre du jeu ; déverrouillés, chacun se déplace à la souris (la position suit la fenêtre du jeu),
  un **clic droit** sur un élément le remet à sa place, et « Replacer tous les éléments » les remet tous.
  Au survol, chaque fenêtre affiche son cadre. En la déplaçant, elle s'aimante aux autres fenêtres et
  aux bords du jeu ; des fenêtres collées bord à bord se déplacent ensemble (**Maj** + glisser pour en
  détacher une seule). Les déplacements sont animés.
- Onglet **Decks** : coller un code de deck ou laisser la détection automatique faire.
- Onglet **Classé** : indiquer son rang une fois par saison (par format) ; Ardoise le suit ensuite et
  estime le temps de jeu jusqu'à la Légende et jusqu'au prochain palier pour chaque deck.
- Ligne de commande (pratique pour tester, console visible en build debug) :
  ```
  ardoise setup                       # écrit log.config
  ardoise replay chemin\Power.log [code]  # rejoue un journal et affiche le suivi
  ardoise deck <code>                 # décode un code de deck
  ardoise import [dossier Logs]       # enregistre les parties des anciens journaux
  ```

## Données

`%APPDATA%\Ardoise\` : `settings.json` (réglages, decks, rang), `ardoise.sqlite` (historique, cartes par
partie), `cache\` (images). Les bases des versions précédentes sont mises à jour automatiquement.

## Mettre à jour la base de cartes

La base (≈ 23 000 cartes, noms FR/EN) est embarquée dans l'exécutable. Après un patch, régénérer depuis
un `CardDefs.xml` récent (dépôt communautaire *hsdata*) :

```
cargo run --release --features build-cards --bin build_cards -- CardDefs.xml assets\cards.json.gz
```

puis recompiler, ou copier le `cards.json.gz` produit dans `%APPDATA%\Ardoise\`.

## Architecture

```
logwatch   suit Logs/Hearthstone_*/Power.log et Decks.log (lecture incrémentale, 100 ms)
power      découpe les lignes (TAG_CHANGE, FULL_ENTITY, SHOW_ENTITY, BLOCK_START…)
processor  choisit le flux (PowerTaskList / GameState), cycle de vie des parties
game       rejoue entités et tags, déduit pioches / cartes jouées / mulligan…
tracker    vues calculées : deck restant, main adverse, compteurs, effets, secrets, ordre du plateau
core       relie journaux, deck actif, historique et rang classé
ranked     rang, paliers, estimation du temps jusqu'à la Légende
db         historique SQLite        settings  réglages JSON
cards      base de cartes           deckstring  codes de deck
images     images des cartes (cache) platform  fenêtre du jeu, curseur (Windows)
ui         interface egui : fenêtre, listes, couche « plateau » posée sur le jeu
```

Les notes d'analyse sont dans [`docs/RETRO_INGENIERIE.md`](docs/RETRO_INGENIERIE.md).

## Tests

```
cargo test
```

Le parseur a été validé sur ~100 journaux réels (2015-2025) : aucune erreur, joueur local identifié
dans toutes les parties hors mode spectateur et puzzles.

## Mentions

Projet personnel non affilié à Blizzard Entertainment. Hearthstone est une marque de Blizzard.
Les noms et données de cartes proviennent des fichiers du jeu.
