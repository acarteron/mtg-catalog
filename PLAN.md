# Plan - App MTG (catalogue + deck building + table de jeu)

## Objectif

Construire une application auto-hebergee pour:
- cataloguer des cartes MTG a partir d'une photo (reconnaissance, visuel officiel, prix, quantite, etat, langue, foil);
- synchroniser la collection sur plusieurs appareils;
- construire des decks en ligne;
- jouer en mode "table virtuelle" temps reel (sandbox manuel, sans moteur de regles MTG complet).

## Principes

- **Fiabilite et rapidite a l'execution avant vitesse de dev**: serveur autoritaire, contrats types (Protobuf), donnees indexees, cache local Scryfall.
- **Client leger**: l'OCR se fait sur le telephone; le serveur gere Scryfall, cache, prix, collection, decks et parties. L'application et le jeu savent tous deux scanner et construire un deck: la logique commune est donc sur le serveur, chaque client n'ecrit que ses ecrans.
- **Auto-heberge Docker**: deploiement reproductible via `docker compose`.
- **Identification carte fiable**: priorite a `set + collector_number (+ lang)`; le nom sert de fallback. L'identifiant stable est `scryfall_id` (une impression dans une langue); `oracle_id` identifie la carte toutes editions confondues.
- **Sandbox d'abord**: le mode jeu du MVP est une sandbox manuelle (les joueurs appliquent les regles). L'application automatique des regles est optionnelle (phase 9, `docs/ENGINE.md`) et rien d'autre n'en depend.
- **Un seul moteur de partie, en Rust**: la sandbox (phase 7) et les regles (phase 9) partagent l'etat, les zones, le melange, les evenements et la vue par joueur. Il recoit une action et rend des evenements; il ne connait ni reseau, ni base, ni horloge. Il peut donc tourner sur le serveur, chez un joueur hote ou sur l'appareil. Seule la version avec serveur est construite en phase 7.
- **Repartition des moteurs**: le moteur de regles dit ce qui est possible, Thalweg dit ce qui est souhaitable et pourquoi (posture, conseils), Estran compose les vagues du mode Horde. Ni Thalweg ni Estran n'arbitrent les regles.
- **Test-first a chaque etape**: avant tout code de comportement, ecrire/mettre a jour les tests (voir `docs/TEST_PLAN.md`), les lancer et constater l'echec attendu (RED), puis implementer le minimum pour passer au vert (GREEN), puis refactorer. Le scaffolding pur est cadre par un smoke test (build/healthcheck). Pas de reseau Scryfall reel en test auto, horloge/RNG injectables, Mongo de test jetable.

## Stack cible

- **Front**: Expo (React Native) + TypeScript + Expo Router (mobile + web PC).
- **Scan**: `expo-camera` + OCR local ML Kit (development build Expo, pas Expo Go).
- **Back-end**: Go.
  - HTTP/JSON pour auth, collection, cartes, decks.
  - WebSocket binaire + Protobuf pour le temps reel (jeu): salles, connexions, journal.
- **Moteur de partie**: Rust (`rules/`), processus separe pilote par le serveur Go.
- **DB**: MongoDB (volume Docker persistant).
- **Infra**: Caddy (TLS/HTTPS) en reverse proxy.
- **Donnees cartes**: Scryfall (lookup, visuels officiels, prix), import bulk hebdomadaire `all_cards` dans Mongo (source principale: resolve, recherche, prix).
- **Client jeu**: application Unity separee, animee, pour PC et tablettes, sur le meme protocole WebSocket binaire + Protobuf. gRPC bidi possible seulement si cible 100% native (pas web).

## Structure du repo

```text
/mtg
  /app        # Expo (mobile + web)
  /server     # Go (API + WS jeu)
  /proto      # Contrats Protobuf (jeu / events)
  /game       # Client Unity (phase 7)
  /rules      # Moteur de partie Rust: parseur, sandbox (phase 7), regles (phase 9)
  /horde      # Adversaire automatique (phase 7b), facultatif: depend d'un depot prive
  /deploy     # docker-compose, Caddyfile, env exemples
  PLAN.md
```

## Modele de donnees (Mongo)

### `users`
- `_id`
- `email`
- `password_hash`
- `created_at`

### `cards_cache`
- `_id`
- `scryfall_id` (unique), `oracle_id`
- `name`, `printed_name`
- `printed_type_line`, `printed_text`: type et texte tels qu'imprimes (absents en anglais)
- `set`, `collector_number`, `lang`
- `finishes` / infos d'edition utiles
- `image_uris` (absent a la racine pour les cartes double-face)
- `card_faces`: `[{ name, printed_name, printed_type_line, printed_text, type_line, mana_cost, colors, oracle_text, power, toughness, loyalty, image_uris }]` (si plusieurs faces)
- `cmc`, `mana_cost`, `type_line`, `colors`, `color_identity`, `legalities` (stats et validation des decks; un format absent de `legalities` veut dire non legal)
- `oracle_text`, `keywords`, `power`, `toughness`, `loyalty` (jeu et moteur de regles)
- `prices` (`eur`, `eur_foil`, `usd`, `usd_foil`, `usd_etched`), en centimes entiers; chaque prix peut etre `null`
- `updated_at`

Index:
- unique `{ scryfall_id: 1 }`
- lookup `{ set: 1, collector_number: 1, lang: 1 }`
- `{ oracle_id: 1 }`
- index de recherche par nom pour l'autocompletion (a definir en phase 3 selon les requetes)

Regles de prix (utilisees partout: detail, valeur collection, valeur deck):
1. prix EUR de l'impression exacte pour le finish demande;
2. sinon prix EUR de l'impression `en` de meme `set + collector_number`, meme finish, marque `estimated: true`;
3. sinon prix `null`: la carte est exclue du total et comptee dans `unpriced_copies`.

Scryfall n'expose pas `eur_etched`: une carte `etched` est donc sans prix EUR (pas de substitution par `eur_foil`).

### `card_names`
- `_id` (`oracle_id`), `scryfall_id` (impression recente, `en` de preference), `name`, `type_line`, `mana_cost`, `image`
- `rank` (popularite), `terms` (noms dans toutes les langues, sans accents ni ponctuation, a partir de chaque mot), `whole` (noms entiers, pour l'import de listes et le scan)
- reconstruite et remplacee d'un bloc a chaque import; sans jetons ni cartes uniquement numeriques

Index:
- `{ terms: 1 }`
- `{ whole: 1 }`

### `imports`
- `_id` (`all_cards`)
- `checked_at`, `source_updated_at`, `imported`, `invalid`

### `user_inventory`
- `_id`
- `user_id`
- `scryfall_id`
- `quantity`
- `condition` (`NM`, `LP`, `MP`, `HP`, `DMG`)
- `language`: langue physique de l'exemplaire. Egale a `lang` de la carte, sauf si Scryfall n'a pas d'entree dans cette langue (on reference alors l'impression `en`)
- `finish` (`nonfoil`, `foil`, `etched`, ...)
- `purchase_price_eur` (optionnel, pas encore gere)
- `tags` (optionnel, pas encore gere)
- `applied_ops`: dernieres cles d'idempotence appliquees (les 50 dernieres de la ligne)
- `created_at`, `updated_at`

Index:
- unique `{ user_id: 1, scryfall_id: 1, finish: 1, condition: 1, language: 1 }`
- liste `{ user_id: 1, updated_at: -1 }`

Regles d'ecriture:
- `POST` ajoute `quantity` a la ligne de la variante (creee si absente). L'en-tete `Idempotency-Key` est obligatoire: l'increment et l'enregistrement de la cle dans `applied_ops` se font dans la meme ecriture atomique du document (pas de transaction, Mongo etant en standalone).
- `PATCH` fixe des valeurs absolues (rejouable sans effet de bord). Si le changement d'etat/finish/langue tombe sur une variante existante: erreur 409 avec l'id de la ligne existante, pas de fusion implicite.

### `decks`
- `_id`
- `user_id`
- `name`
- `format`
- `cards`: `[{ scryfall_id, qty, board }]` (`main`, `side`, `maybe`, `commander`)
- `version`: augmente a chaque modification; une ecriture sur une version perimee est refusee (409)
- `create_key`: cle d'idempotence de la creation
- `created_at`, `updated_at`

Index:
- `{ user_id: 1, updated_at: -1 }`
- unique `{ user_id: 1, create_key: 1 }`

### `games` (phase jeu)
- `_id` (game_id)
- `code` (a donner a l'autre joueur), `creator`, `create_key` (une creation rejouee ne cree rien de plus)
- `players`: `[{ user_id, seat, name, deck_name, deck }]` (`deck`: copie figee au chargement)
- `mode` (`sandbox`, `rules`), `rules_profile` (version des regles)
- `status` (`waiting`, `active`, `finished`), `winner`
- `life`, `start` (premier etat, cote serveur uniquement)
- `created_at`, `updated_at`

Index:
- `{ "players.user_id": 1, updated_at: -1 }`
- unique `{ code: 1 }`, unique `{ creator: 1, create_key: 1 }`

### `game_events` (phase jeu)
- `game_id`
- `seq` (monotone par partie)
- `event_id` (unique, genere par le serveur)
- `client_cmd_id` (genere par le client; absent pour un event d'origine serveur)
- `type`
- `payload` (la commande, sa place et sa graine: de quoi la rejouer; jamais envoye aux clients)
- `digest` (empreinte de l'etat obtenu: un rejeu different est detecte)
- `ts`
- `actor_id`

Index:
- unique `{ game_id: 1, seq: 1 }`
- unique `{ game_id: 1, event_id: 1 }`
- unique partiel `{ game_id: 1, actor_id: 1, client_cmd_id: 1 }` quand `client_cmd_id` existe (une commande produit un seul event)

### `game_snapshots` (phase jeu)
- `game_id`
- `seq`
- `state` (complet, cote serveur uniquement)
- `ts`

## Etat d'avancement (2026-12-31)

| Phase | Etat | Reste a faire |
|---|---|---|
| 0 a 3 - Cadrage, infra, base, API | Fait | |
| 4 - Application collection | Presque fini | Essai sur un vrai telephone et sur l'iPad (Safari), lecteurs d'ecran compris |
| 5 - Scan | Ecrit, a essayer | Mesure sur une trentaine de vraies cartes avec un vrai telephone; iPad (module Swift) |
| 6 - Decks | Ecrit, a essayer | Essai sur un vrai telephone et sur l'iPad |
| **7 - Jeu (moteur Rust, Unity)** | **Serveur fait, client ecrit, a essayer** | Installer Unity et essayer le client (PC, puis tablette Android); corriger ce que cet essai montre; scan dans le jeu; iPad |
| 7b - Mode Horde (optionnel) | Serveur fait et deploye, client ecrit, essaye dans Unity: difficilement jouable | Rendre la table praticable (tout est manuel, trop de boutons), puis regler la difficulte; decider de la licence d'Estran avant toute distribution |
| 8 - Durcissement | Commence | Sauvegarde quotidienne et restauration en place; le reste a faire |
| **9 - Moteur de regles** | M0, M1 et M2 faits: tours, mana, pile, cibles, sorts, capacites activees, combat et mots-cles. Deux decks Pauper se jouent en entier. Pas encore relie au serveur ni au jeu | M6 (liaison au serveur), le jeu Unity refait autour des decisions du moteur, puis M3 (capacites declenchees, jetons, marqueurs) |

Ce tableau est mis a jour a la fin de chaque etape, dans le meme commit. Ce qui depend de l'utilisateur est dans `docs/A_FAIRE.md`.

Details:

- Phase 0 (Cadrage): fait. Mono-repo cree (`app/`, `server/`, `proto/`, `deploy/`), conventions figees dans le plan, `docs/TEST_PLAN.md` redige, skill `test-first` ajoute.
- Phase 1 (Infra Docker): fait (smoke test). `deploy/docker-compose.yml`, `deploy/Caddyfile`, `deploy/.env.example`, `deploy/smoke.sh` et `server/Dockerfile` en place. Smoke test OK (`docker compose up -d --build` + `GET /healthz` => `{"ok":true}`).
- Phase 2 (DB/index): fait. Connexion Mongo et index au demarrage, `/healthz` lie a Mongo (503 si Mongo est arrete), secret JWT obligatoire, API liee a `127.0.0.1`, sauvegarde quotidienne et restauration testees (`deploy/test.sh`, `deploy/smoke.sh`). Validation de schema Mongo non retenue: les donnees sont validees par l'API.
- Phase 3 (API catalogue/collection): fait. Import bulk Scryfall fait et teste en conditions reelles (2026-12-23: 552 385 cartes, aucun refus, 2 min 12 s), lance par l'API: import hebdomadaire (`CARDS_SYNC_DAYS`), seulement si le fichier a change; `api sync` force un import; nouvel essai une heure apres un echec. Mesure: seules 1119 cartes francaises sur 60 634 ont un prix EUR, contre 99 386 sur 117 653 en anglais; le repli sur l'impression `en` est indispensable. Contrat `server/openapi.yaml` et routes `cards/resolve` et `cards/search` faits et testes sur le catalogue reel. Comptes faits et testes (inscription sur invitation, connexion, routes protegees, limite de tentatives, CORS). Collection et liste des editions faites et testees sur une copie du catalogue reel: 20 envois simultanes de la meme cle comptent une seule fois; pour 20 000 lignes, valeur en 2 s environ et page de 200 lignes en moins de 0,2 s. Prix d'achat et etiquettes remis a plus tard.
- Phase 4 (application): version web faite et essayee dans un vrai navigateur (connexion, ajout par numero ou par nom, liste, filtre, valeur, modification, suppression, consultation serveur arrete, francais et anglais, changement de serveur). Servie par Caddy a la meme adresse que l'API. Version Android construite et essayee sur emulateur (connexion, ajout, liste, session gardee, consultation serveur arrete, mode sombre). Identifiant Android: `re.chasam.mtg`.
- Phase 5 (scan): route `cards/recognize` et ecran "Par photo" faits. Lecture sur l'appareil (ML Kit, module Kotlin `app/modules/card-reader`), aucune photo n'est envoyee. Mesure sur 29 photos simulees a partir de scans Scryfall (floues, penchees), avec le vrai catalogue: bonne carte 29 fois sur 29, edition exacte en premier 25 fois; 4 ms par recherche. Les cartes francaises d'avant 2003 n'ont pas de scan et ne sont pas mesurees. ML Kit ne lit ici que l'alphabet latin.
- Phase 6 (decks): API, ecrans de liste, de creation et de modification faits et essayes dans un vrai navigateur et sur l'emulateur Android avec le vrai catalogue (liste en francais et en anglais, ligne inconnue, carte interdite, ajout par nom, export). Import d'une liste en 0,3 s, lecture d'un deck en moins de 15 ms. Accessibilite faite, voir la phase 4. Les noms entiers demandent un nouvel import du catalogue: il se lance seul au prochain deploiement (2 min environ).
- Phase 7 (jeu): cote serveur, fait. Moteur `rules/crates/table` (29 actions, 150 parties au hasard verifiees: aucune carte cachee ne fuit), processus `engine`, routes `/api/games`, WebSocket, journal et snapshots. Essai avec les vraies images Docker et le vrai catalogue: deux joueurs automatiques (`server/cmd/opponent`) finissent une partie de 192 evenements a travers Caddy, moteur puis API redemarres en cours de route. Les 18 versions des regles choisissent le mulligan, les cartes admises et les rappels. Cote client (`game/`): la logique C# est testee, y compris contre le vrai serveur, et suit une partie entiere jusqu'au meme etat que lui. Les ecrans Unity (connexion, parties, decks, table animee, test de 100 cartes) sont ecrits et compilent, mais **n'ont jamais tourne**: Unity n'est pas installe. Restent aussi le scan dans le jeu, prevu apres le premier essai, et l'annulation d'un coup (optionnelle, non faite). L'API ne cree que des parties a 2; le moteur en accepte 4.
- Phase 7b (Horde): programme `horde/`, a part et facultatif, car Estran est un depot prive: le reste du depot public se construit sans lui. Un a trois joueurs ensemble, un siege automatique dans le moteur. Ecart avec le plan: pas de WebSocket, le serveur l'interroge apres chaque evenement sur un socket local, avec la vue de son siege et sa memoire, gardee dans le journal; rejeu et redemarrages donnent ainsi la meme partie. Estran s'adapte bien sans route: sa progression est le numero de la vague. Essais avec la vraie API et de vraies cartes: un joueur automatique seul, puis deux ensemble avec les regles de 1994, jusqu'a la fin; partie complete rejouee a l'identique apres un arret des trois programmes. Le joueur automatique ne bloque jamais et perd toujours: la difficulte n'est pas encore jugee par une personne. Image Docker construite et essayee par `deploy/test.sh`. Pas fait: choisir son propre deck comme horde.
- Phase 9 (moteur de regles): jalon M0 fait en avance (parseur de texte Oracle et mesure de couverture dans `rules/`). 35,3 % des cartes comprises en entier, 58,4 % en Pauper. Jalon M1 fait (2027-01-01, `rules/crates/engine`): le moteur pose une question a la fois avec les reponses legales; mulligan, tours, priorite, terrains, mana, creatures, combat et actions basees sur l'etat. 10 000 parties au hasard finies sans erreur (5,5 millions de reponses, 2 min 16 s). Il joue 422 cartes reelles: creatures sans texte, terrains et sources d'un mana. Jalon M2 fait (2027-01-01): pile, cibles, sorts, capacites activees, flashback, recyclage et mots-cles de combat; 3 778 cartes reelles jouees, dont 2 603 en Pauper. Priorite donnee a cette phase: sans regles appliquees, le jeu Unity est difficilement jouable; son ecran attend le moteur.

## Phases

### Phase 0 - Cadrage
**But**: figer le perimetre et les conventions.
- Definir MVP catalogue: scan/import, identification, visuel officiel, prix, quantite, etat, langue, foil, synchro compte.
- Definir MVP jeu: deck builder + table virtuelle 2 joueurs (sandbox).
- Figer conventions: `scryfall_id`, etats, finish, devise EUR par defaut.
- Definir les ecrans: Login, Scan, Confirmation carte, Collection, Detail carte, Decks, Deck builder, Table de jeu.
- Creer le mono-repo (`app`, `server`, `proto`, `deploy`).
- Definir la strategie de test (unitaires/integration/fonctionnels) et le workflow test-first par etape.

**Sortie**: spec courte + schema ecrans + schema DB + `docs/TEST_PLAN.md`.

### Phase 1 - Infrastructure Docker
**But**: base auto-hebergee fiable.
- `deploy/docker-compose.yml`: `caddy`, `api`, `mongo`.
- `server/Dockerfile`: build Go multi-stage (binaire statique).
- Caddy reverse proxy TLS (HTTPS obligatoire pour mobile/web).
- Variables d'env (`MONGO_URI`, `JWT_SECRET`, `SCRYFALL_USER_AGENT`, etc.).
- Healthcheck API (`/healthz`), restart policy.
- API joignable de l'exterieur uniquement via Caddy (port `8080` lie a `127.0.0.1`).
- Mongo non expose publiquement, volume persistant `./mongo_data`.

**Tests first (avant implementation)**:
- Definir le smoke test cible: `docker compose up -d --build` + `GET /healthz` = 200.
- Verifier RED: le smoke test echoue tant que la stack/fichiers deploy ne sont pas en place.
- Puis creer les fichiers deploy et relancer le smoke test jusqu'au GREEN.

**Sortie**: `docker compose up -d --build` lance la stack et le smoke test healthcheck passe.

### Phase 2 - Base de donnees et index
**But**: schema stable et requetes rapides.
- Creer les collections et la validation de schema (si utile).
- Creer les index au demarrage de l'API.
- Definir les regles de normalisation (`set` lowercase, langue, finish, condition).
- Mettre en place sauvegarde Mongo planifiee + procedure de restauration testee (avant toute donnee reelle).

**Tests first (avant implementation)**:
- Ecrire tests integration Mongo: creation des index attendus + contraintes d'unicite (users, cards_cache, user_inventory, game_events).
- Ecrire tests unitaires des regles de normalisation (set/langue/finish/condition).
- Verifier RED (tests echouent), implementer la connexion/index/normalisation, puis GREEN.

**Sortie**: DB prete, indexes en place, backup/restauration documentes, tests d'index/normalisation verts.

### Phase 3 - API Go catalogue/collection
**But**: coeur metier testable sans UI.
- Auth:
  - `POST /api/auth/register`
  - `POST /api/auth/login` (JWT, 30 jours; pas de revocation individuelle: changer `JWT_SECRET` deconnecte tout le monde)
  - commandes du serveur `api user add EMAIL` et `api user password EMAIL` (sans code d'invitation; pas de role admin)
  - `POST /api/auth/password` (avec le mot de passe actuel) et `POST /api/auth/reset` (oubli: code a usage unique cree par `api user reset EMAIL`, 24 heures; pas d'envoi d'e-mail)
  - mots de passe de 10 a 200 caracteres, haches avec Argon2id
  - multi-utilisateur; inscription sur invitation (`REGISTRATION_INVITE_CODE`, inscription fermee si absent)
  - rate limit sur toutes les routes `/api/auth`, en un seul compte: 20 tentatives par adresse et par quart d'heure, en memoire; CORS strict (`CORS_ORIGINS`)
  - toutes les autres routes `/api` demandent un token, recherche de cartes comprise
- Import bulk Scryfall (a faire en premier):
  - `all_cards` (toutes les langues; `default_cards` est surtout en anglais), lu en streaming (fichier JSONL compresse, champ `jsonl_download_uri`), ecrit par lots;
  - upsert par `scryfall_id`, relancable sans doublon; un import interrompu laisse le cache utilisable;
  - execution hebdomadaire (les prix fixent le rythme), sert au resolve, a la recherche et aux prix.
- Cartes:
  - `POST /api/cards/resolve` (input: `set`, `collector_number`, `lang?`); sans numero, passer par la recherche
  - `GET /api/cards/search` (nom, sur les donnees locales; utilise par l'ajout manuel et le deck builder)
  - `GET /api/cards/:oracle_id/printings` (editions papier, la plus recente d'abord, `lang?`)
- Collection:
  - `GET /api/collection` (pages de 1 a 200 lignes, `cursor`)
  - `POST /api/collection` (ajout de quantite, `Idempotency-Key` obligatoire)
  - `PATCH /api/collection/:id`
  - `DELETE /api/collection/:id`
  - `GET /api/collection/value` (`total_eur_cents`, `copies`, `estimated_copies`, `unpriced_copies`; en nombre d'exemplaires)
- Logique `resolve`:
  - lookup Mongo (alimente par le bulk);
  - version `en` si la langue n'existe pas, sinon une autre langue (signale dans la reponse);
  - pas d'appel unitaire a Scryfall: le catalogue complet a au plus une semaine de retard, et une route ouverte ne doit pas declencher de requetes sortantes. A revoir si des cartes manquent en pratique;
  - validation/normalisation;
  - reponse avec visuel officiel + prix.
- Fiabilite/perf:
  - timeouts contextuels Mongo/Scryfall;
  - `User-Agent` Scryfall explicite;
  - fraicheur des prix visible via `updated_at`.

**Tests first (avant implementation)**:
- Ecrire tests unitaires: normalisation, import bulk (fixture reduite), resolve et recherche (repli de langue, erreurs), auth/JWT, ajout idempotent, calcul valeur (prix estimes et manquants).
- Ecrire tests integration: routes HTTP + Mongo reel, Scryfall mock HTTP (pas de reseau reel), auth/protection routes, isolation user.
- Verifier RED par cas, puis implementer endpoint par endpoint jusqu'au GREEN.

**Sortie**: API testee (tests Go unitaires + integration + curl), CRUD collection fonctionnel.

### Phase 4 - Front Expo collection (sans scan)
**But**: valider le flux metier avant OCR.

**Prerequis, pour le mobile seulement**: hebergement et domaine decides, avec un certificat reconnu par les telephones (le certificat local de Caddy pour `localhost` ne l'est pas par defaut).

- Ecrans: Adresse du serveur, Login, Collection, Detail carte, Ajout manuel, Parametres.
- Adresse du serveur: demandee au premier lancement (pre-remplie sur le web), verifiee avant d'etre gardee, modifiable dans les parametres. En changer ferme la session: le jeton d'un serveur n'est jamais envoye a un autre.
- Langue de l'application: celle de l'appareil (francais, sinon anglais), modifiable dans les parametres. Une carte s'affiche dans la langue ou elle a ete ajoutee, texte compris. La recherche part de la langue de l'appareil.
- Texte des cartes: symboles de mana et d'engagement dessines (images Scryfall), leur code si l'image manque.
- Accessibilite: symboles lus dans la phrase, titres, messages et quantites annonces, contrastes (4,5 pour les textes, 3 pour le bord des champs), taille de texte du systeme, zones tactiles de 44 px. Verifiee par des tests, et dans un navigateur par axe et un parcours au clavier seul, focus visible. Reste a ecouter avec de vrais lecteurs d'ecran (VoiceOver, TalkBack, NVDA).
- Tests en deploiement local d'abord (voir `deploy/README.md`).
- Flux manuel: saisie `set + numero` -> resolve -> confirmation -> ajout (quantite/etat/langue/finish).
- TanStack Query (cache/retry/invalidation). Zustand non retenu: l'etat local de React suffit.
- Gestion reseau fragile: nouveaux essais automatiques puis a la demande, avec une `Idempotency-Key` conservee tant que l'ajout ne change pas. Pas de file d'attente hors connexion: l'echec est affiche.
- Affichage des prix estimes et du nombre de cartes sans prix.
- Version web Expo pour gestion confortable sur PC.
- Consultation hors connexion: la derniere collection chargee reste lisible (copie locale en lecture seule, effacee a la deconnexion, date de mise a jour affichee). Les modifications demandent le serveur.
- Ordre: version web d'abord, sur la machine de developpement; mobile une fois l'acces des telephones decide.

**Tests first (avant implementation)**:
- Ecrire tests unitaires front: parsing/normalisation saisie, mapping etat/finish/langue, calcul valeur affichee.
- Ecrire tests composants/hooks: formulaire ajout, ecran confirmation, etats loading/erreur, invalidation cache apres mutation (API mockee).
- Verifier RED, puis implementer les ecrans/flux jusqu'au GREEN.

**Sortie**: collection utilisable et synchronisee sur mobile/PC, tests front des flux critiques verts.

### Phase 5 - Scan photo mobile
**But**: saisie rapide et fiable.

**Prototype prealable (a faire tot, des la phase 3)**: essayer ML Kit sur une trentaine de vraies cartes (recentes, foil, francaises, anciennes sans numero imprime) et noter le taux de lecture correcte de `SET + numero`. Le resultat confirme ou modifie l'approche avant de construire l'ecran.

- Ecran Scan mobile (camera + cadre).
- OCR local ML Kit.
- Partage avec le jeu (phase 7): le client envoie les lignes de texte lues, avec leur position, et le serveur (Go) rend les cartes candidates. Le parser n'est ecrit et teste qu'une fois.
- Parser prioritaire, sur le serveur: ligne bas de carte (`SET`, `collector_number`, langue); nom en fallback, avec choix de l'edition (cas des cartes anciennes sans numero).
- Ecran de confirmation obligatoire (OCR + carte Scryfall resolue avant ajout).
- Fallbacks: recherche manuelle, import photo.
- Option secours (plus tard): envoi image au serveur si OCR local echoue.

**Tests first (avant implementation)**:
- Ecrire tests unitaires de parsing OCR avec fixtures (propres/bruitees, `O/0`, `I/1`, `123a`).
- Ecrire tests de flux UI (API mockee): scan -> proposition -> confirmation obligatoire -> ajout; fallback manuel/import.
- Verifier RED puis GREEN sur ces tests. Valider ensuite la camera/OCR reelle sur appareil (smoke manuel, hors CI).

**Sortie**: scan -> carte officielle correcte -> ajout en quelques actions, parsing/flux couverts par tests.

### Phase 6 - Deck builder
**But**: construire et gerer des decks.
- API CRUD decks (create/list/update/delete).
- Ajout/retrait cartes, quantites, boards (`main/side/maybe/commander`).
- Recherche cartes via `GET /api/cards/search` (autocompletion).
- Import/export texte (format MTG Arena).
- Validation basique par format (nombre de cartes, copies comptees par `oracle_id`, legalite Scryfall) en avertissement.
- Stats deck: courbe de mana, types, couleurs, valeur estimee.
- Validation, stats et import/export sont calcules par le serveur: le jeu (phase 7) a son propre ecran de deck sur la meme API.
- Chaque deck porte un numero de version: une modification faite sur une version perimee est refusee, pour que l'application et le jeu ne s'ecrasent pas.

**Tests first (avant implementation)**:
- Ecrire tests unitaires: regles deck (boards, copies, tailles), import/export Arena (round trip), stats.
- Ecrire tests integration API: CRUD deck + isolation utilisateur.
- Ecrire tests UI deck builder (mock API) pour ajout/retrait/quantites/boards.
- Verifier RED puis GREEN par increment.

**Sortie**: decks editables/synchronises sur tous les appareils, regles et CRUD couverts par tests.

**Ajoute le 2026-12-31**:
- [x] Un seul composant "carte" (`app/src/ui/card-row.tsx`) pour les cartes possedees et celles d'un deck: vignette, nom, cout, fiche depliable. Chaque ecran donne ce qui lui est propre (etat, prix, boutons - et +).
- [x] Construire un deck depuis la collection (`/build/[id]`): depuis la liste ("Construire un deck", nouveau ou existant) ou depuis le deck ("Depuis ma collection"). Filtres par nom, type et couleur. Depasser ce qu'on possede est signale, pas refuse; les terrains de base ne sont pas comptes.

**Revue de l'interface (2027-01-01)**, 16 ecrans, ordinateur et telephone: 13 points releves et traites.
- [x] Menu permanent (Collection, Decks, Parametres): en bas sur telephone, dans l'en-tete a partir de 768 px. Avant, deux boutons de l'accueil sortaient de l'ecran sur telephone.
- [x] Tri, filtres repliables sans les perdre, affichage en images (memorise), langues repliees, bouton d'ajout toujours visible.
- [x] Probleme d'un deck affiche sur la carte concernee; actions rares sous "Plus"; "Commandant" seulement dans les formats qui en ont un.
- [x] Lignes allegees: seuls l'etat, la finition et la langue inhabituels sont ecrits; un prix estime est precede de "≈".
- [ ] A essayer sur un vrai telephone, avec un lecteur d'ecran.

### Phase 7 - Mode jeu temps reel (sandbox manuel)
**But**: jouer en ligne de facon fiable, sans moteur de regles complet.
- Protocole temps reel: **WebSocket binaire + Protobuf**.
  - Messages types: `Command`, `Event`, `Snapshot`, `Ack`, `Error`.
  - Champs: `game_id`, `player_id`, `seq`, `event_id`, `client_cmd_id`, `ts`.
- Moteur Rust (crate `rules/crates/table`, pur, sans I/O):
  - valide les actions minimales (appartenance carte, zone source valide, tour de parole optionnel);
  - applique l'action, incremente `seq`, rend l'event complet et la vue de chaque joueur;
  - produit et recharge les snapshots.
- Serveur Go autoritaire (ordre des commandes par salle):
  - authentifie, tient les salles et les connexions;
  - transmet les commandes au moteur sans les interpreter;
  - journalise l'event (`game_events`), puis envoie a chaque joueur sa vue.
- Liaison Go/Rust: processus Rust separe (`rules/crates/service`), messages Protobuf sur socket local. Le moteur ne garde rien: Go lui donne l'etat a chaque commande et recoit le suivant, donc un redemarrage du moteur ne perd rien. Si c'est l'API qui redemarre, elle recharge le dernier snapshot et rejoue la suite du journal.
- Information cachee:
  - events, snapshots et reprises passent par une projection par joueur: main adverse, ordre des bibliotheques et cartes face cachee sont masques (seuls les nombres sont visibles);
  - un event masque garde son `seq`, pour que chaque client recoive une suite sans trou;
  - la seed de shuffle n'est jamais envoyee; elle vient d'un generateur cryptographique en production.
- Fiabilite:
  - ack par commande;
  - idempotence des commandes via `client_cmd_id` (index unique); deduplication cote client via `event_id`/`seq`;
  - reprise via `last_seq` ou snapshot complet;
  - ping/pong + timeouts + reconnexion;
  - snapshots periodiques.
- Actions sandbox: creer/rejoindre salle, charger deck, shuffle (seed serveur), draw, move, tap/untap, counters, points de vie, de/piece, chat, undo limite (optionnel).
- Actions explicites de tour: joueur actif, numero de tour, phase, fin de tour, declaration d'attaquants et de bloqueurs, degats, passer. Le serveur les diffuse sans verifier les regles; le mode Horde et Thalweg en ont besoin.
- Chaque salle declare son mode (`sandbox` seul au depart), pour pouvoir ajouter `rules` sans changer le protocole existant. Le meme moteur porte les deux.
- La version des regles (actuelles, 9e edition...) est choisie a la creation de la partie et enregistree avec elle. Seules les cartes deja parues a cette date sont admises (par `oracle_id`, une reedition recente reste jouable). En sandbox elle regle le mulligan et affiche un rappel; en mode `rules`, voir `docs/ENGINE.md` (section 6).
- Possible plus tard, non construit ici: moteur embarque dans le client (hors ligne, bot) ou partie hebergee par un joueur. Dans ce dernier cas, l'hote peut techniquement lire les cartes cachees: a reserver aux parties entre amis.
- Client jeu: **Unity**, application separee de la collection (Expo).
  - Cibles: PC (Linux/Windows/macOS) et tablettes (Android, iPad). Le telephone et le navigateur ne sont pas vises.
  - Ordre: PC d'abord, puis tablette Android, puis iPad (demande un Mac ou une construction en ligne, et un compte Apple payant).
  - Des le premier ecran: tout se fait au doigt comme a la souris (pas d'action reservee au survol ou au clic droit) et les cartes restent lisibles sur une tablette.
  - Avant le vrai client, un prototype sur la tablette: une centaine de cartes affichees et animees, fluidite mesuree.
  - Le jeu permet aussi de construire un deck et de scanner des cartes, sans quitter le jeu:
    - ecran de deck en C#, sur les routes de la phase 6;
    - scan sur tablette: camera Unity et ML Kit par un petit module natif (Kotlin, puis Swift), puis la route de reconnaissance de la phase 5, avec la meme confirmation obligatoire;
    - PC: pas de ML Kit. Le telephone sert de scanner pour le deck ouvert sur le PC; une lecture par webcam est a evaluer plus tard.
    - ordre: table jouable avec un deck existant, puis ecran de deck, puis scan.
  - Le client Unity gere le rendu plateau/interaction; il appelle l'API Go (auth, decks) et le WS jeu.
  - Le serveur reste autoritaire (moteur Rust pour la validation, Go pour l'ordre, le journal et la reconnexion).
  - Projet dans `/game`; logique cliente (etat, protocole, placement des cartes, textes) en C# pur, testee avec `dotnet test` sans Unity; rendu valide en smoke manuel.
  - Avant Unity, valider le protocole de bout en bout avec un client Go minimal (celui des tests d'integration).
  - WebGL Unity possible plus tard, mais lourd; non prevu.

**Tests first (avant implementation)**:
- Ecrire tests unitaires Rust du moteur: validation action, seq monotone, idempotence, replay/snapshot, shuffle seedee deterministe, projection par joueur (aucune information cachee ne fuit).
- Ecrire tests integration WS+Mongo+moteur: arret du moteur en cours de partie puis reprise sans perte, 2 clients, ack, diffusion, reprise `last_seq`/snapshot, deconnexion/reconnexion.
- Ecrire tests contrat Protobuf (encode/decode + fixtures golden) avant de brancher le client.
- Verifier RED puis GREEN par increment (protocole -> moteur -> WS -> client).

**Sortie**: 2 joueurs jouent en sandbox, se reconnectent, retrouvent l'etat, invariants temps reel couverts par tests.

### Phase 7b - Mode Horde (optionnel)
**But**: jouer seul ou en cooperation contre un adversaire automatique, sans moteur de regles.
- Processus Rust separe, interroge par le serveur apres chaque evenement; il ne recoit que sa vue.
- La horde revele ses cartes, les pose et attaque a chaque tour. Les joueurs resolvent les effets particuliers.
- Thalweg regle la pression (accelerer, laisser souffler) et l'explique aux joueurs.
- Estran compose les vagues: la route est ignoree, la progression est le numero de la vague.
- Prerequis avant distribution: licence d'Estran decidee.

**Tests first (avant implementation)**:
- Ecrire tests de rejeu: meme graine et memes actions donnent les memes vagues et les memes explications.
- Ecrire tests de regulation: une perte de PV rapide fait baisser la pression.
- Ecrire test integration: une partie complete contre un joueur scripte.

**Sortie**: une partie Horde se joue de bout en bout et se rejoue a l'identique.

### Phase 8 - Durcissement production perso
**But**: stabilite, securite, recuperation.
- Auth: rotation du secret JWT, revue des limites posees en phase 3 (rate limit, CORS).
- Nouveau test de restauration des sauvegardes (mises en place en phase 2) sur des donnees reelles.
- Logs structures + metriques (latence resolve, erreurs Scryfall, WS reconnects, latence actions jeu).
- Tests:
  - Go: unitaires/integration (resolve, cache, inventaire, protocole jeu, idempotence).
  - Front: tests des flux critiques (ajout manuel, scan, collection, deck).
  - Charge: rafale d'actions sur une salle.
- Observabilite Scryfall (compteurs, backoff, alertes erreurs/quota).

**Tests first (avant implementation)**:
- Ajouter d'abord les tests de securite/robustesse manquants (rotation du secret JWT, timeouts, retries bornes).
- Ajouter un test de charge leger (rafale actions salle) et un smoke test backup/restauration.
- Verifier RED puis GREEN; conserver la suite complete en non regression.

**Sortie**: service auto-heberge stable, sauvegarde, diagnosticable, suite de non regression en place.

### Phase 9 - Moteur de regles (optionnel)
**But**: appliquer les regles MTG pour un ensemble de cartes supporte.
- S'ajoute au moteur de la phase 7 (etat, zones, evenements et vues deja en place).
- Conception, jalons M0 a M6, tests et risques: `docs/ENGINE.md`.
- Une carte est comprise en entier ou refusee; elle reste jouable en sandbox.
- Decks Pauper en premier (meilleure couverture mesuree).
- Forge sert de reference de comparaison, et de solution de repli si le point de decision apres M3 est negatif.
- Le bot adversaire vient ensuite: coups legaux fournis par le moteur, posture donnee par Thalweg.

**Sortie**: deux joueurs finissent une partie avec des decks supportes, regles appliquees par le moteur.

## Ordre d'execution recommande

1. Phases 0 -> 1 -> 2 -> 3 -> 4 (catalogue utilisable, valeur immediate).
2. Phase 5 (scan photo), avec le prototype OCR mene des la phase 3.
3. Phase 6 (deck builder).
4. Phase 7 (sandbox temps reel).
5. Phase 7b (mode Horde), puis phase 9 (moteur de regles), toutes deux optionnelles.
6. Phase 8 en continu (des la phase 1 pour logs/sauvegardes de base).

## Decisions a prendre

- Hebergement: machine locale, VPS, ou NAS (impact TLS/reseau/sauvegardes). A trancher avant l'usage sur telephone; un reseau prive (Tailscale) evite d'acheter un domaine et d'ouvrir un port. Sur x86, verifier que le CPU supporte AVX (requis par `mongo:8`).

## Decisions prises

- Inventaire par variante complete (carte, finish, etat, langue).
- Multi-utilisateur des le debut, inscription sur invitation.
- Un seul moteur de partie en Rust, pour la sandbox puis les regles, independant de l'endroit ou il tourne. Le serveur Go reste pour les comptes, la collection, les decks et les salles.
- Regles en Rust, alimente par un parseur du texte Oracle anglais; Forge en reference.
- Contrat HTTP ecrit a la main dans `server/openapi.yaml`: les types des clients en sont generes, les tests Go verifient les reponses. Le jeu reste en Protobuf.
- Import bulk Scryfall `all_cards` comme source principale des cartes et des prix.
- Client jeu: **Unity**, un jeu anime sur PC et tablettes (Android, iPad), PC d'abord. Il sait aussi construire un deck et scanner; la collection complete reste dans Expo. Liaison: protocole WebSocket binaire + Protobuf vers le back-end Go.

## Notes

- Les prix Scryfall sont des prix de marche par edition/finish, pas des prix ajustes selon l'etat. L'etat est stocke pour la gestion de collection.
- Respecter les conditions d'usage Scryfall: User-Agent identifie, requetes raisonnables, cache.
- Le moteur de regles est hors MVP: voir `docs/ENGINE.md`.
