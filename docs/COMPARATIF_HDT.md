# Ardoise vs Hearthstone Deck Tracker (HSReplay) — comparatif v1.59.7

Analyse du 26/10/2026 sur l'installation locale de HDT (`%LOCALAPPDATA%\HearthstoneDeckTracker\app-1.59.7`) :

- `HearthstoneDeckTracker.exe` inspecté avec REA (`inspect_managed_artifact`, évidence
  `ev_1893ce61…`) : assemblage .NET Framework 4.7.2, 4 429 types, 26 482 méthodes, 20 ressources.
- Métadonnées lues avec `dnfile` : liste des espaces de noms / types, 1 758 textes d'interface (en + fr-FR),
  175 vues WPF compilées (BAML).
- Pour l'affichage des cartes : sources publiques correspondantes (`Utility/Themes/*BarImageBuilder.cs`,
  `Controls/CardTile.xaml(.cs)`, `Config.cs`) et mesure des calques du thème par défaut (« dark »).

Rien n'est copié (ni code, ni images, ni textes) : seul le fonctionnement est décrit.

## 1. Comment HDT dessine une ligne de deck (thème « dark », par défaut)

Une ligne fait **217 × 34 px** (Ardoise : 24 px de haut). Calques dans l'ordre :

| # | Calque | Zone | Rôle |
|---|---|---|---|
| 1 | Image de la carte (bandeau HearthstoneJSON) | x 83 → 217 (134 px), décalée de 23 px à gauche s'il y a une case de quantité | l'illustration n'occupe que **le tiers droit** |
| 2 | Fondu | x 34 → 217 | gris uni (49,49,49) opaque sur ~90 px puis dégradé vers transparent : **le nom est toujours sur un fond uni** |
| 3 | Case de quantité | 34 px à droite, gris uni | « 2 » en or (240,195,72) ; ★ pour une légendaire seule |
| 4 | Icône « créée » | à gauche de la case | carte générée |
| 5 | Cadre | 1 px noir autour | sépare les lignes sans interstice |
| 6 | Gemme de coût | carré 34 × 34 à gauche | bleu (49,134,222) à 40 %, bord noir ; variante colorée par rareté en option |
| 7 | Coût | police condensée 20 px, blanche, **contour noir 2 px** | |
| 8 | Nom | x 38, police condensée 13 px, blanche, contour noir 2 px ; la taille **diminue** si le nom ne tient pas | jamais tronqué |
| 9 | Assombrissement | voile noir 60 % sur toute la ligne | carte épuisée (quantité 0) |
| 10 | Surbrillance | bord 1-2 px + voile coloré ~9 % | vert = en main, orange = dernière piochée, sarcelle = synergie |

Animations (option) : apparition (hauteur 0 → 1 en 0,5 s + fondu 1 s), disparition (0,7 s),
flash de la ligne quand sa quantité change (0,5 s aller, 0,5 s retour).

Autres thèmes : *classic* (cadre doré), *frost*, *minimal* (image floutée sur toute la ligne, quantité
colorée par rareté, pas de case). Options : cadres et gemmes colorés selon la rareté.

**Pourquoi c'est plus lisible qu'Ardoise 0.9** : texte sur fond uni (l'image est à droite, derrière
la case de quantité), texte à contour noir plutôt qu'ombre portée, lignes plus hautes (34 px), police
condensée qui rétrécit au lieu de couper le nom.

## 2. Fonctionnalités de HDT absentes d'Ardoise

Déjà présentes dans Ardoise (pour mémoire) : listes joueur / adversaire, probabilités de pioche,
compteurs, effets actifs, cartes liées, synergies, ordre d'arrivée, secrets possibles, âge et marques
des cartes adverses, PV / mana / main max, attaque du plateau, chrono, guide de mulligan (stats
locales), haut / bas du deck, sideboards, surpioche Godfrey, C'Thun, deck adverse renseigné,
détection automatique du deck, historique, stats par classe, suivi du rang et objectif Légende,
adversaire déjà croisé.

### Affichage des listes
- Mise en page « bandeau » façon HDT (§1) et **thèmes** de lignes (dark, classic, frost, minimal).
- Cadres / gemmes de coût colorés selon la rareté ; étoile ★ pour les légendaires.
- **Animations** des cartes (apparition, disparition, flash quand la quantité change).
- Opacité et échelle séparées joueur / adversaire, « même échelle pour les deux ».
- « Ne pas réinitialiser les decks après la partie ».

### En partie
- **The OutFinder** : au survol d'une carte qui génère du hasard (Découverte, « carte aléatoire »…),
  affiche le *pool* complet (n cartes) avec filtres par mot-clé, coût, attaque, vie, et la médiane.
- **Alerte de chrono** : son + clignotement quand il reste X secondes.
- Notifications : début de tour (clignotement de la barre des tâches), résultat de partie, progression
  d'XP de la passe de récompenses.
- **Raccourcis clavier** (masquer l'overlay, etc.).
- État de la batterie (PC portable).
- Fenêtres séparées (deck joueur, deck adverse, chrono) utilisables sur un second écran.
- Fenêtre « capturable » pour le stream (fond chroma key).

### Decks
- **Éditeur de deck** (créer / modifier à la main, recherche de cartes).
- **Export** : capture d'écran du deck (image), code, liste texte.
- **Versions de deck** (historique des modifications, stats par version).
- **Notes** de deck et fenêtre de note après chaque partie ; étiquettes ; archives ; favoris.
- Import depuis un lien web ou le presse-papiers.
- Courbe de mana, icônes d'extensions.

### Statistiques
- Fenêtre de stats avec **filtres avancés** : période / saison, mode, rang, nombre de tours, pièce,
  résultat, nom d'adversaire, notes, classe adverse.
- **Graphiques** (winrate dans le temps, par classe adverse), « faits saillants » (meilleur / pire
  matchup).
- Ignorer les parties à 0 tour ou dont le deck ne correspond pas.

### Rediffusions
- Enregistrement des parties et **visionneuse de replay** tour par tour (HDT : en ligne sur HSReplay ;
  Ardoise garde déjà les cartes jouées par tour dans `game_plays`).

### Autres modes
- **Arène** : aide au draft (scores — données en ligne), synergies du deck, stats et récompenses
  d'arène, archivage automatique.
- **Champs de bataille** : simulateur de combat (« Bob's Buddy »), compteur de tour, tier 7, types de
  serviteurs disponibles / bannis, récapitulatif de session et cote, navigateur de serviteurs, guides.
- Mercenaires, Donjons / Duels (modes anciens).

### Système
- Démarrer avec Windows, lancer Hearthstone au démarrage, fermer avec Hearthstone, zone de
  notification, démarrer réduit, mises à jour automatiques, extensions (plugins).

### Hors de portée d'Ardoise (choix « 100 % local, journaux seulement »)
- Tout ce qui lit la mémoire du jeu (HearthMirror) : collection, rang exact, pseudo adverse immédiat.
- Tout ce qui dépend des serveurs HSReplay : winrates mondiaux du mulligan, scores Arenasmith,
  méta, envoi des replays.

## 3. Choix retenus (questionnaire du 26/10/2026) et état

| Fonctionnalité | État |
|---|---|
| Lignes « bandeau » façon HDT (§1) | fait en 0.10.0 |
| Listes : réduction automatique (trop hautes ou chevauchant une autre liste), redimensionnement à la souris (bords gauche / droit / bas, clic droit = taille d'origine), cadre au survol | fait en 0.11.0 |
| Filtres de l'historique : période / saison / dates, mode, format, résultat, ordre, tours, classe adverse, pseudo, version de deck | fait en 0.11.0 |
| Ne pas compter les parties à 0 tour ou jouées avec un autre deck (≥ 3 cartes de départ hors liste) | fait en 0.11.0 |
| Graphiques : winrate jour par jour (cumulé + 20 dernières), meilleurs / pires matchups (≥ 3 parties) | fait en 0.11.0 |
| Versions de deck : un code joué = une version, dates, bilan, cartes ajoutées / retirées, filtre par version | fait en 0.11.0 |
| Visionneuse de replay locale (bouton ▶ dans l'historique, tour par tour, deux colonnes) | fait en 0.11.0 |
| OutFinder : pool déduit du texte de la carte (Découverte = classe + neutres ; aléatoire = toutes classes ; type, race, école, coût exact / mini / maxi, mot-clé, légendaire, classe imposée, « autre classe », « du passé ») ; résumé dans l'aperçu + onglet avec filtres coût / mot-clé | fait en 0.11.0 (199 cartes Standard reconnues) |
| Notifications : clignotement de Hearthstone et son au début du tour, bulle de résultat | fait en 0.11.0 |
| Zone de notification (icône, menu, réduire / fermer / démarrer dans la zone) | fait en 0.11.0 |
| Listes dans des fenêtres Windows normales (2e écran, stream) | fait en 0.11.0 |
| Arène : séries (un deck = une série), bilan par classe jouée et adverse | fait en 0.11.0 |
| Champs de bataille : place finale et héros enregistrés, onglet (place moyenne, top 4, par héros, session), panneau en jeu (tour, types de serviteurs en jeu, session) | fait en 0.11.0 |
| Réparation des parties enregistrées à l'envers avant la v0.9 (au premier lancement) | fait en 0.11.0 |

Non faisables sans lire la mémoire du jeu ni les serveurs HSReplay :
- **progression d'XP** : aucun journal ne l'écrit (vérifié sur Achievements.log, Net.log, Hearthstone.log du 26/10) ;
- **aide au draft d'arène** : HDT lit les choix en mémoire ; sans `Arena.log` réel à analyser, non implémentée ;
- **types bannis / cote BG** : non écrits dans Power.log ; Ardoise affiche les types *vus* (serviteurs de la partie).

Non retenus : thèmes multiples, couleurs de rareté, animations, alerte de chrono, raccourcis
clavier, éditeur de deck, notes / étiquettes, export en image, démarrage avec Windows.

Mise en page 0.10 (`src/ui/widgets.rs`, `card_row`) : ligne de 30 px (× échelle), gemme de coût
carrée bleutée, fond uni (49,49,49) derrière le nom, illustration sur ~62 % à droite avec fondu
(uni jusqu'à 55 %, transparent à 83 %), case de quantité (or, ou ★ pour une légendaire seule),
textes à contour noir qui rétrécissent jusqu'à 60 %, voile ~60 % pour une carte épuisée, cadre
1 px, surbrillances vert / orange / sarcelle. `ardoise apercu-lignes <dossier>` : fenêtre de test.
