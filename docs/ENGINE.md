# Moteur de regles MTG (Rust)

Conception du mode `rules` (phase 9 du plan). La sandbox (phase 7) n'en depend pas et reste le filet pour les cartes non supportees.

Les deux modes partagent un seul moteur de partie en Rust. La phase 7 en ecrit la base (`crates/table`), la phase 9 y ajoute les regles (`crates/engine`). Le tout est pur: une action entre, des evenements sortent; pas de reseau, de base ni d'horloge. L'aleatoire vient d'une graine fournie. Le meme code peut donc tourner sur le serveur, chez un joueur hote ou sur l'appareil.

Les numeros `CR` renvoient aux Comprehensive Rules. Ils sont a relire dans la version courante au moment d'implementer chaque partie.

## 1. Perimetre

Dans le perimetre: parties a 2 joueurs, regles appliquees par le moteur, cartes comprises en entier par le parseur ou decrites a la main.

Hors perimetre au depart: multijoueur a plus de 2, Commander, cartes qui agissent hors de la partie, tours controles par un adversaire, boucles infinies avec raccourci (une limite de garde arrete la partie en erreur explicite).

## 2. Chaine complete

```text
texte Oracle -> lexer -> parseur -> IR (abilities) --+
                                                     +-> CardDef -> moteur -> evenements -> vue par joueur
descriptions manuelles (IR ecrite a la main) --------+
```

Regle centrale: **une carte est comprise en entier ou refusee**. Le moteur ne lit jamais de texte. Une partie `rules` refuse au lancement un deck qui contient une carte non supportee, en la nommant.

| Crate | Role | Etat |
|---|---|---|
| `rules/crates/oracle` | lexer, parseur, IR, mesure de couverture | premiere version |
| `rules/crates/table` | objets, zones, joueurs, melange, evenements, vue par joueur, snapshots, actions de la sandbox; pur, sans I/O | phase 7 |
| `rules/crates/engine` | par-dessus `table`: tours, priorite, pile, combat, effets; pur, sans I/O | M2 fait |
| `rules/crates/service` | processus sur socket local, pilote par le serveur Go, pour les deux modes | phase 7 |

## 3. Ce que la mesure dit

Mesure du 2026-12-22 sur le bulk `oracle-cards` de Scryfall (cartes papier legales dans au moins un format), premiere version du parseur:

| Format | Cartes avec texte | Comprises en entier | Part |
|---|---|---|---|
| Standard | 5443 | 1591 | 29,2 % |
| Pioneer | 15220 | 5702 | 37,5 % |
| Modern | 22685 | 8846 | 39,0 % |
| Pauper | 10300 | 6018 | 58,4 % |
| Commander | 31296 | 11053 | 35,3 % |
| Toutes | 31318 | 11058 | 35,3 % |

A lire avec prudence:
- "comprise" veut dire traduite en IR, pas jouable: chaque mot-cle et chaque effet reste a executer par le moteur;
- 45 cartes comprises, reparties regulierement, ont ete relues a la main sans contresens. C'est un sondage, pas une preuve;
- les tournures manquantes sont tres dispersees. La plus frequente (`where X is the number...`) ne debloque a elle seule qu'environ 250 cartes;
- 15 977 cartes ne butent que sur une seule ligne, mais sur 7 506 tournures differentes. Traiter les 500 plus frequentes porterait la couverture vers 56 % au mieux.

Consequence: viser des decks precis, pas un pourcentage global. Pauper est le meilleur format de depart.

## 4. Etat de partie

```rust
struct Game {
    objects: SlotMap<ObjectId, GameObject>, // cartes, jetons, sorts, capacites en pile
    players: Vec<PlayerState>,              // PV, mana, compteurs, terrain joue
    zones: Zones,                           // listes ordonnees d'ObjectId
    turn: TurnState,                        // tour, etape, joueur actif, priorite, passes
    effects: Vec<ContinuousEffect>,         // avec horodatage et duree
    pending: Vec<PendingTrigger>,           // capacites declenchees a mettre en pile
    work: Vec<Task>,                        // resolution en cours, reprenable
    rng: Rng,                               // graine fournie par le serveur
}
```

- **Identifiants, pas de references**: les objets se designent par `ObjectId`. Un objet qui change de zone devient un nouvel objet (CR 400.7), donc recoit un nouvel identifiant. Une cible devenue perimee se detecte ainsi sans cas special.
- **Derniere information connue**: a chaque depart du champ de bataille, on garde une copie des caracteristiques (CR 608.2h). Les capacites "quand cette creature meurt" en ont besoin.
- **Etat clonable et serialisable**: necessaire pour rejouer, reprendre et tester.
- **Caracteristiques calculees, jamais stockees**: force, types et capacites se recalculent depuis les valeurs imprimees et les effets actifs. Un cache est possible plus tard, apres mesure.

## 5. Boucle du moteur

```rust
fn advance(&mut self) -> Outcome;                         // avance jusqu'a une decision ou la fin
fn answer(&mut self, d: Decision) -> Result<(), Illegal>; // la seule entree

enum Outcome { Need(DecisionRequest), Over(Winner) }
```

Avant chaque priorite, dans cet ordre, jusqu'a stabilite (CR 117.5):
1. verifier les actions basees sur l'etat, toutes ensemble (CR 704): 0 PV, blessures mortelles, endurance 0, regle des legendes, aura sans support, jeton hors du champ de bataille;
2. mettre en pile les capacites declenchees en attente: joueur actif d'abord, chaque joueur ordonne les siennes (CR 603.3b);
3. donner la priorite. Si tous passent: resoudre le sommet de la pile, ou passer a l'etape suivante si elle est vide.

### Decisions

Le moteur pose une question avec ses reponses legales; le client choisit, il n'invente pas de coup.

| Demande | Contenu |
|---|---|
| `Priority` | actions legales: passer, lancer, activer, jouer un terrain |
| `Targets` | par cible: candidats, minimum, maximum |
| `Modes`, `X`, `PayMana` | choix possibles; paiement automatique propose |
| `Attackers`, `Blockers` | creatures autorisees et contraintes |
| `DamageOrder`, `OrderTriggers` | elements a ordonner ou repartir |
| `ChooseObjects`, `YesNo`, `Mulligan` | candidats, minimum, maximum |

### Resolution reprenable

Une resolution peut s'arreter pour poser une question ("vous pouvez defausser une carte"). Elle n'est donc pas une fonction Rust recursive mais une pile de taches (`work`): chaque `Effect` de l'IR empile ses sous-taches, et une question laisse la pile en place. L'etat reste ainsi serialisable au milieu d'un sort.

## 6. Mecanismes difficiles

| Mecanisme | Approche |
|---|---|
| **Lancer un sort** (CR 601) | copie de l'etat, puis annonce, modes, cibles, couts, paiement. Un echec restaure la copie |
| **Capacites declenchees** (CR 603) | chaque evenement est compare aux declencheurs; les departs du champ de bataille regardent l'etat d'avant. La condition "si" est verifiee deux fois |
| **Remplacement et prevention** (CR 614 a 616) | tout changement passe par un evenement *propose*, modifie puis applique. Chaque remplacement ne s'applique qu'une fois par evenement; le joueur affecte choisit l'ordre |
| **Effets continus** (CR 613) | recalcul par couches: copie, controle, texte, type, couleur, capacites, force/endurance. Horodatage dans chaque couche, puis dependances |
| **Cibles** (CR 608.2b) | reverifiees a la resolution. Si toutes sont illegales, rien ne se passe |
| **Combat** (CR 506 a 511) | attaquants, bloqueurs, initiative en deux passes, pietinement, contact mortel |
| **Mana** (CR 605) | les capacites de mana n'utilisent pas la pile. Le paiement automatique garde les sources les plus flexibles |

Le passage par un evenement propose est a poser **des le premier jalon**: l'ajouter plus tard obligerait a reecrire tous les effets.

### Versions des regles

La version des regles se choisit a la creation de la partie et ne change plus. C'est une donnee (`RulesProfile`) lue par le moteur a chaque point de divergence, jamais une copie du moteur.

| Difference | A verifier dans les regles de l'epoque |
|---|---|
| Blessures de combat sur la pile | de la 6e edition (1999) a M10 (2009) |
| Brulure de mana | jusqu'a M10 (2009) |
| Regle des legendes | changee avec Kamigawa (2004), puis M14 (2013) |
| Mulligan | Paris, puis Vancouver (2015), puis Londres (2019) |
| Lien de vie, contact mortel | capacites declenchees avant M10 |
| Ordre des blessures entre bloqueurs | ajoute avec M10, retire avec Foundations (2024) |

- Premier profil: les regles actuelles. Un second (9e edition, 2005) vient apres M3; d'ici la, les points de divergence sont isoles mais un seul comportement est ecrit.
- Avant la 6e edition, il n'y a pas de pile (lots, interruptions): sandbox seulement.
- Limite: Scryfall ne donne que le texte Oracle actuel. Un ancien profil applique les anciennes regles a des textes modernes. Une carte dont le sens a change demande une description manuelle par profil.
- Cartes utilisables: seulement celles parues a la date du profil. Une carte est admise si son `oracle_id` a au moins une impression papier dont `released_at` ne depasse pas cette date; l'exemplaire joue peut etre une reedition plus recente. Le serveur le controle au chargement du deck, dans les deux modes, et nomme les cartes refusees.

## 7. Evenements et information cachee

Le moteur emet des evenements complets (`CardDrawn`, `DamageDealt`, `ZoneChanged`...). Une fonction pure en tire la vue de chaque joueur:

```rust
fn view(&Game, PlayerId) -> PlayerView;
fn redact(&Event, PlayerId) -> VisibleEvent;
```

Une carte cachee garde un identifiant opaque, renouvele a chaque melange, pour qu'on ne puisse pas la suivre dans la bibliotheque.

## 8. Integration avec le serveur Go

- Processus Rust separe. Le serveur Go garde comptes, decks, salles et connexions.
- Chaque salle a un mode, `sandbox` ou `rules`, portes tous deux par ce service. Go transmet les commandes sans les interpreter, tient le journal et envoie a chacun sa vue.
- Fait en phase 7 pour la sandbox: le service ne garde aucun etat. Go envoie l'etat, la commande et 32 octets d'alea neufs; il recoit le nouvel etat et ce que chacun peut voir. L'alea n'entre pas dans l'etat, il n'est que dans le journal.
- Protobuf, en plus des messages de la phase 7: `DecisionRequest`, `DecisionResponse`, `PlayerView`.
- Persistance: profil de regles + graine + decks + suite des decisions + version du moteur et des cartes. Rejouer redonne exactement la partie; des instantanes evitent de tout rejouer.
- Une partie commencee finit avec la version du moteur et des cartes qui l'a ouverte. Sinon le rejeu diverge.

## 9. Bot et Thalweg

- Le mode Horde (phase 7b, `horde/`) a deja un siege automatique et une boucle question/reponse avec la vue du siege (`Think`, `Thought`): le bot peut les reprendre.
- Le bot se connecte comme un joueur et ne recoit que sa vue.
- Le moteur lui fournit les coups legaux. Thalweg donne la posture (`race`, `stabilize`, `hold-back`) et son explication; un selecteur note les coups selon cette posture.
- Pour simuler des coups d'avance, le bot tire au hasard les cartes qu'il ne voit pas. Il ne clone jamais l'etat reel, ce serait tricher.

## 10. Jalons

Chaque jalon suit le test-first et finit sur un critere verifiable.

| Jalon | Contenu | Critere de sortie |
|---|---|---|
| **M0** | parseur, IR, couverture | fait: 35,3 %, tests verts |
| **M1** (fait) | tours, priorite, terrains, mana, creatures sans texte, combat simple, actions basees sur l'etat, evenements proposes | deux bots aleatoires finissent 10 000 parties sans erreur ni invariant viole |
| **M2** (fait) | pile, cibles, sorts et capacites activees simples, mots-cles de combat | un deck Pauper choisi se joue en entier |
| **M3** | capacites declenchees, jetons, marqueurs, derniere information connue | deux decks Pauper differents, resultats conformes a Forge |
| **M4** | couches completes, auras, equipements, seigneurs | cas d'ecole des couches et des dependances |
| **M5** | remplacement, prevention, cartes copiees | cas d'ecole de CR 616 |
| **M6** | decisions dans le service et le protocole, reprise, client | deux humains finissent une partie avec coupure et reprise |

### Ce que M1 a fixe (2027-01-01)

- `Game` contient une `Table`: zones, identifiants, vues par joueur et sauvegarde sont ceux de la sandbox. `table::rules` donne au moteur les gestes elementaires, sans controle.
- L'entree est `answer(joueur, reponse, graine) -> (partie, evenements)`; `request()` dit qui doit repondre et ce qui est legal. Ces choix legaux sont recalcules depuis l'etat, jamais stockes. Une question nomme des cartes cachees: elle n'est envoyee qu'a son joueur.
- Tout changement passe par `happen` (evenement propose, remplace, applique, raconte). `replaced` ne remplace rien pour l'instant. Seules exceptions: le melange et le depot des cartes du mulligan.
- Le moteur lit le texte Oracle anglais fourni a part (`Printed`), pas celui de l'exemplaire, qui peut etre en francais. Le deck est refuse avec le nom et la raison de chaque carte non jouee; la reserve n'est pas controlee.
- Cartes jouees: creatures sans texte, terrains, artefacts et creatures a `{T}: Add` un seul mana, soit 422 cartes reelles. Couts en mana colore, incolore, generique et hybride a deux couleurs; X, phyrexian, neigeux et `{2/W}` refuses.
- Paiement automatique: reserve de mana d'abord, puis terrains et artefacts les moins polyvalents, creatures en dernier. Le joueur peut engager ses sources lui-meme avant de lancer.
- Profils acceptes: `current` et `fdn`. Les autres ordonnent les bloqueurs ou ont un autre mulligan.
- Regles relues dans la version du 2026-11-06.
- A faire avec les cartes qui le permettront: priorite pendant le nettoyage (CR 514.3a), ordre des cartes mises ensemble au cimetiere, marqueurs poison.

### Ce que M2 a fixe (2027-01-01)

- L'IR est traduite, a la lecture de la carte, en un petit programme propre au moteur (`program.rs`): des cibles et des instructions. Ce qui n'a pas d'instruction fait refuser la carte, avec le morceau en cause.
- Jouer une carte commence par une annonce (mode, cibles, sacrifices, defausses). Rien ne change sur la table et l'adversaire ne voit rien avant le dernier choix: `Cancel` revient en arriere. Seul ce qui peut aller au bout est propose.
- Une resolution peut s'arreter pour poser une question (defausse, sacrifice, regard) et reprendre. Le programme, la position et les choix deja faits sont dans l'etat.
- Une capacite en pile est un objet de la `Table` qui disparait en partant; le moteur sait d'ou elle vient et ce qu'elle vise (`is_ability`, `aims`). A montrer dans le protocole en M6.
- Derniere information connue: ce qui quitte une zone est garde jusqu'a ce que la pile soit vide.
- Force, endurance et mots-cles sont recalcules. Les effets "jusqu'a la fin du tour" sont une liste, sans couches (M4).
- `Printed` porte les couleurs donnees par Scryfall: ni le cout ni le texte ne les disent toujours.
- `replaced` sert maintenant: terrains qui arrivent engages, exil apres flashback, protection, brouillard.
- Mots-cles joues: vol, portee, initiative, double initiative, pietinement, contact mortel, lien de vie, vigilance, celerite, menace, defenseur, flash, indestructible, defense talismanique, linceul, protection, peur, intimidation, ombre, equitation, furtivite (skulk), changelin, traversee des terrains de base, flashback, recyclage.
- Mesure: 3 778 cartes reelles jouees sur 30 816 a une seule face, dont 2 603 en Pauper (422 apres M1). 75 relues, sans contresens.
- Decks: bleu-rouge (`TEMPO`) et vert-blanc (`KEYWORDS`), legaux en Pauper, dans `tests/common.rs`. Chaque carte et chaque facon de la jouer sont vues dans les parties au hasard.
- Limites connues: les capacites de mana a plusieurs manas s'activent a la main, le paiement automatique ne les compte pas; les blessures et destructions simultanees sont racontees une par une; une capacite gratuite peut etre activee sans fin (garde a poser en M6).

**Point de decision apres M3**: continuer, ou integrer Forge comme moteur. Si M3 demande beaucoup plus d'effort que M1 et M2 reunis, Forge est la voie raisonnable.

## 11. Tests

- **Scenarios**: un etat de depart, des decisions, un etat attendu. Un fichier par regle, nomme d'apres son numero CR.
- **Invariants** apres chaque decision: chaque carte dans une seule zone, nombre de cartes constant hors jetons, aucun identifiant perime utilise, toute reponse proposee est acceptee.
- **Parties aleatoires**: graine affichee en cas d'echec, donc rejouable.
- **Determinisme**: meme graine et memes decisions donnent les memes evenements.
- **Fuites**: deux etats qui ne different que par une information cachee donnent la meme vue.
- **Comparaison avec Forge**: memes situations, memes resultats. Chaque ecart est tranche avec les CR, pas en faveur de Forge par defaut.

## 12. Risques

| Risque | Parade |
|---|---|
| Carte mal comprise en silence | refus par defaut, relecture d'echantillons, comparaison avec Forge |
| Longue traine des tournures | viser des decks precis; IR ecrite a la main pour les cartes isolees |
| Mots-cles acceptes par le parseur mais absents du moteur | le moteur publie la liste de ce qu'il execute; une carte n'est supportee que si toute son IR y figure |
| Texte Oracle modifie par une mise a jour | empreinte de l'IR par carte; un changement est signale et relu |
| Effort total sous-estime | point de decision apres M3 |
