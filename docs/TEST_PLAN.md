# Plan de test - App MTG

## 1. Objectif

Definir une strategie de test fiable et maintenable pour l'application MTG (catalogue, collection, decks, table de jeu). Le but est de detecter vite les regressions metier, de securiser les integrations (Mongo, Scryfall, WebSocket) et de valider les parcours utilisateur critiques.

Workflow d'execution: appliquer le skill projet `.agents/skills/test-first/SKILL.md` (test-first a chaque etape).

Ce plan couvre:
- tests unitaires;
- tests d'integration;
- tests fonctionnels (API et parcours utilisateur).

## 2. Perimetre

Composants concernes:
- `server/` (Go): auth, resolution carte Scryfall, cache, collection, decks, jeu temps reel.
- `app/` (Expo/React Native/TS): ecrans, formulaires, etat client, appels API, scan/confirmation.
- `proto/` (Protobuf): contrats de messages temps reel.
- `game/` (Unity): logique cliente du jeu (etat, protocole); rendu en smoke manuel.
- `deploy/` (Docker/Caddy/Mongo): demarrage stack, healthchecks, persistance.

Hors perimetre MVP:
- moteur de regles MTG complet (la table de jeu est une sandbox manuelle; tests du moteur dans `docs/ENGINE.md` section 11);
- tests de charge a grande echelle (on prevoit seulement des tests de charge legers);
- certification stores mobile.

## 3. Principes

- Priorite a la fiabilite des donnees: aucune action ne doit corrompre l'inventaire ou l'ordre des events de partie.
- Determinisme: tests reproductibles, pas de dependance au reseau externe par defaut.
- Isolation: les tests unitaires ne touchent ni Mongo ni Scryfall reel.
- Integration reelle locale: Mongo reel en conteneur pour les tests d'integration serveur.
- Contrats stables: `scryfall_id` est l'identifiant carte canonique; les messages jeu sont versionnes.
- Pyramide de tests: beaucoup d'unitaires, un socle d'integration, quelques fonctionnels critiques.
- Test-first par etape: pour chaque etape/feature, ecrire ou mettre a jour les tests avant le code de comportement, lancer les tests et constater l'echec attendu (RED), implementer le minimum pour passer (GREEN), puis refactorer. Exception: le scaffolding pur (init projet, câblage, Dockerfile) est valide par un smoke test/build.

## 3.1 Workflow test-first (par etape)

1. Definir le perimetre (comportement attendu, hors perimetre, niveau de test).
2. Ecrire les tests d'abord (cas nominal, erreurs, cas limites) en s'appuyant sur la matrice section 11.
3. Lancer le test cible et verifier qu'il echoue pour la bonne raison (RED).
4. Implementer le minimum de code de production pour faire passer le test.
5. Relancer le test cible puis la suite du package/module (GREEN).
6. Refactorer en gardant les tests verts, puis lancer format/lint/vet.
7. Consigner les tests/commandes/resultats dans le rapport de l'etape.

Regle: pas de changement de comportement sans test associe (sauf scaffolding pur couvert par smoke test).

## 4. Outils et conventions

### Serveur (Go)
- Framework: `go test`.
- Assertions: stdlib `testing` (+ `testify` si ajoute plus tard, optionnel).
- Mock HTTP Scryfall: `httptest.Server`.
- Integration Mongo: MongoDB lance via Docker Compose (service dedie de test) ou conteneur local.
- Couverture: `go test ./... -coverprofile=cover.out`.
- Execution:
  - Unitaires: `go test ./...`
  - Integration: `go test -tags=integration ./...` (ou variable `INTEGRATION=1` selon convention retenue)
  - Tout: `go test ./... && go test -tags=integration ./...`

### Front (Expo/TypeScript)
- Runner: Jest (config Expo).
- UI/components/hooks: React Native Testing Library.
- Mock reseau: MSW (ou mock fetch) pour isoler l'UI.
- E2E/fonctionnel UI (phase ulterieure): Maestro ou Detox (a choisir quand l'app mobile existe).
- Execution:
  - `npm test` (ou `pnpm test`) dans `app/`
  - `npm run test:ci` pour mode non interactif.

### Moteur de regles (Rust)
- Dans `rules/`: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- Couverture des cartes: binaire `coverage` (voir `rules/README.md`), hors CI car il demande le bulk Scryfall.

### Horde (Rust, facultatif)
- Dans `horde/`: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`. Demande l'acces au depot d'Estran.
- Avec le serveur: `HORDE_BIN`, sinon ces tests sont sautes et `deploy/test.sh` le dit.

### Client jeu (Unity)
- Dans `game/`: `dotnet test Tests/Tests` (logique, sans Unity) et `dotnet build Tests/Table` (les ecrans compilent). Avec `LIVE_URL` et `PASSWORD`, une vraie partie contre un serveur: voir `game/README.md`.
- Messages partages par Go, Rust et C#: `proto/golden`.
- Runner: Unity Test Framework (mode Edit pour la logique sans rendu).
- Fixtures Protobuf partagees avec le serveur.

### Contrats / proto
- Verification generation Protobuf: commande de generation + `git diff --exit-code` sur les fichiers generes.
- Tests de compatibilite: fixtures de messages binaires (golden files) pour les messages critiques.

### Conventions generales
- Nommage: `Test<Sujet>_<Cas>_<ResultatAttendu>`.
- Chaque bug corrige ajoute un test de non regression.
- Pas de secrets reels dans les tests; `.env.test` avec valeurs locales.
- Horloge injectable dans le code metier (pour tests temps/prix/expiration JWT).
- RNG injectable pour le shuffle (seed controlee).

## 5. Tests unitaires

But: valider la logique pure, rapidement, sans I/O externe.

### 5.1 Serveur: config
- Chargement des valeurs par defaut.
- Parsing des durees (`JWT_EXPIRY` en duree Go ou en secondes).
- Valeurs invalides: fallback sur defaut (comportement documente), sauf secrets.
- `JWT_SECRET` absent ou de moins de 32 caracteres: refus de demarrer. `CORS_ORIGINS` avec `*`: refus de demarrer.

### 5.2 Serveur: normalisation metier
- `set` normalise en minuscule.
- `lang` par defaut et validation, y compris les codes Scryfall de plus de 2 lettres (`zhs`, `zht`).
- `condition` dans l'ensemble autorise (`NM`, `LP`, `MP`, `HP`, `DMG`).
- `finish` dans l'ensemble autorise (`nonfoil`, `foil`, `etched`, etc.).
- Quantite > 0, devise EUR par defaut.

### 5.3 Serveur: resolution et recherche de cartes
Sur les donnees locales, avec un lecteur en memoire:
- Lookup `set + collector_number + lang`; casse et zeros en tete du numero ignores, numero exact prioritaire.
- Carte introuvable: 404; entree invalide: 400; erreur interne: 500 sans detail.
- Recherche: debut de chaque mot, toutes langues, sans accents ni ponctuation; mot entier d'abord, puis popularite.
- Recherche: une entree par carte, sans jetons ni cartes uniquement numeriques.
- Contrat: chaque reponse testee est validee contre `server/openapi.yaml`.
- Langue indisponible: retour de la version `en`, signale dans la reponse.
- Prix manquant: carte retournee avec prix null, sans echec.
- Mapping vers `cards_cache`: `scryfall_id`, `oracle_id`, `cmc`, `type_line`, `colors`, `color_identity`, `legalities`, `prices`, `updated_at`.
- Carte double-face: images lues dans `card_faces` quand `image_uris` est absent a la racine.

Import bulk (fixture reduite):
- Lecture en streaming et ecriture par lots.
- Relance: aucun doublon, prix mis a jour.
- Entree invalide: ignoree et comptee, l'import continue.
- Fichier tronque: erreur remontee, donnees existantes conservees.

### 5.4 Serveur: auth
- Hash mot de passe: hash non vide et different du mot de passe.
- Verification mot de passe correcte/incorrecte.
- Generation JWT: claims attendus (`user_id`, expiration).
- Validation JWT: token valide accepte, token expire refuse, signature invalide refusee.
- Email normalise (trim/lowercase) pour eviter les doublons logiques.
- Connexion: meme erreur pour un compte inconnu et un mauvais mot de passe.
- Inscription: refusee si le code d'invitation est faux ou non configure.
- Mot de passe change avec l'actuel, ou avec un code: refuse si faux, expire, deja utilise ou remplace; meme reponse pour un compte inconnu; un mot de passe refuse n'use pas le code.
- Commandes `user add` et `user password`: marchent inscriptions fermees, memes regles d'e-mail et de mot de passe, ancien mot de passe refuse apres changement.

### 5.5 Serveur: collection
- Ajout: cree une ligne si variante absente.
- Ajout: incremente la quantite si variante existante (cle unique user + scryfall_id + finish + condition + language).
- Ajout sans `Idempotency-Key`: refuse.
- `PATCH`: valeurs absolues, rejouable sans changer le resultat.
- Suppression: refuse si ressource d'un autre utilisateur.
- Calcul valeur collection: somme `quantity * prix` selon finish/devise.
- Prix absent dans la langue de la carte: prix de l'impression `en` (meme set/numero/finish), compte dans `estimated_copies`.
- Aucun prix EUR (dont `etched`): exclu du total, compte dans `unpriced_copies`.
- Pagination/tri liste (`updated_at desc`): aucune ligne perdue ni repetee, curseur invalide refuse.
- Finish absent de la carte ou langue pour laquelle une autre carte existe: refuse.
- Carte retiree du catalogue: la ligne reste visible, sans carte ni prix.

### 5.6 Serveur: decks
- Ajout carte: increment quantite.
- Retrait carte: suppression ligne a 0.
- Boards valides (`main`, `side`, `maybe`, `commander`) uniquement.
- Validation format basique:
  - limite copies (ex: 4) comptee par `oracle_id` (editions et langues confondues), avec exceptions terrain de base;
  - taille deck selon format (avertissements, pas blocage dur sauf regle explicite).
- Import/export texte Arena: round trip sur exemples valides.
- Ligne import invalide: erreur de parsing localisee (numero de ligne/message clair).

### 5.7 Moteur de partie Rust (jeu sandbox)
- Application d'action valide: produit l'event attendu et incremente `seq`.
- Action invalide: rejet (carte absente, zone source invalide, joueur non proprietaire selon regle sandbox).
- Idempotence: meme `client_cmd_id` du meme joueur rejoue la meme reponse, pas de double event.
- Projection par joueur: main adverse, ordre des bibliotheques, cartes face cachee et seed absents des events, snapshots et reprises.
- Event masque: `seq` conserve, suite sans trou pour chaque joueur.
- Ordre deterministe: deux actions sequentielles donnent le meme etat final.
- Reprise: calcul des events manquants depuis `last_seq`.
- Snapshot: etat reconstruit = etat obtenu par rejeu des events.
- Shuffle: meme seed => meme ordre.

- Version des regles: carte parue apres la date du profil refusee et nommee; reedition recente d'une carte ancienne acceptee; carte parue le jour meme acceptee; impression numerique ignoree.

### 5.8 Front: utilitaires et parsing scan
- Parser OCR bas de carte: extrait `set` et `collector_number` depuis lignes realistes.
- Cas bruites OCR (`O/0`, `I/1`, espaces, casse): normalisation correcte.
- Fallback nom quand numero absent.
- Construction requete resolve: priorite `set+collector_number+lang`.
- Calcul valeur affichee (prix manquant => affichage "indisponible", prix estime => signale).
- Mapping etat/finish/langue UI <-> API.

### 5.9 Front: composants/hooks
- Formulaire ajout manuel: validation champs requis.
- Ecran confirmation scan: affiche donnees OCR et carte resolue avant ajout.
- Etat des ecrans: transitions (loading, erreur, confirmation).
- Hooks TanStack Query: invalidation collection apres ajout/modif/suppression (mock API).
- Adresse du serveur: demandee au premier lancement, refusee si rien ne repond ou si ce n'est pas un serveur MTG; en changer ferme la session et n'envoie jamais l'ancien jeton.
- Langue: celle de l'appareil, anglais si non traduite; choix garde; le nom et le texte d'une carte ne changent pas avec la langue de l'application.
- Symboles: texte decoupe sans perte, adresse de chaque image, nom en toutes lettres, code affiche si l'image manque.
- Hors connexion: derniere collection lisible avec sa date, modifications refusees clairement, copie effacee a la deconnexion.
- Nouvel essai d'un ajout: meme `Idempotency-Key`; contenu modifie: nouvelle cle.
- Copie locale recente: remplacee des que le serveur repond, y compris dans un formulaire non modifie.

### 5.10 Moteur de regles: parseur Oracle
- Une ligne est comprise en entier ou refusee; aucun mot n'est ignore.
- "it" et "that creature" designent le bon antecedent, sans creer de nouvelle cible; sans antecedent sur, refus.
- Un mode ou une capacite accordee non compris fait refuser toute la carte.
- Toute carte mal comprise trouvee a la relecture ajoute un test avant correction.

### 5.11 Moteur de regles: partie
- Un scenario par regle, nomme d'apres son numero dans les Comprehensive Rules (`rules/crates/engine/tests/rules/`).
- Une reponse hors des choix proposes est refusee; chaque choix propose est accepte.
- Parties au hasard jusqu'au bout: invariants apres chaque reponse, sauvegarde relue a l'identique, aucune information cachee dans la vue ou la question d'un joueur. 200 par defaut, 10 000 avec `GAMES=10000` a la fin d'un jalon.
- Decks au hasard: 60 parties avec les cartes des tests, ou avec toute liste au meme format (`REAL_CARDS=cartes.tsv`).
- Les deux decks Pauper des tests: chaque carte est lancee, rejouee du cimetiere ou activee au moins une fois dans les parties au hasard.
- Paiement du mana compare a une recherche exhaustive.

## 6. Tests d'integration

But: valider l'assemblage des modules avec dependances reelles locales.

### 6.1 API + Mongo
Environnement: API Go + MongoDB reel (conteneur), base de test vide par suite.

- Demarrage API: `EnsureIndexes` cree les index attendus.
- Contrainte unicite `users.email`.
- Contrainte unicite `cards_cache.scryfall_id`.
- Contrainte unicite variante `user_inventory`.
- Contrainte unicite `game_events (game_id, seq)`, `(game_id, event_id)` et `(game_id, actor_id, client_cmd_id)`; plusieurs events sans `client_cmd_id` restent acceptes.
- Ajout collection rejoue avec la meme cle, y compris en parallele et sur une ligne absente: quantite ajoutee une seule fois.
- `PATCH` vers une variante existante: 409 avec l'id de la ligne existante, aucune ligne modifiee.
- CRUD collection persiste et relit correctement.
- `updated_at` mis a jour sur modification.
- Requete liste collection utilise l'index/tri attendu (verification fonctionnelle + plan si utile).

### 6.2 Import Scryfall (mock HTTP)
Scryfall simule par `httptest.Server` (pas d'appel reseau reel).

- Headers `User-Agent` et `Accept` presents sur les requetes sortantes.
- Reponse 4xx/5xx, JSON invalide ou telechargement incomplet: erreur propre, nouvel essai une heure plus tard.
- Au plus un import par intervalle (7 jours par defaut) sauf demande explicite, seulement si le fichier a change, ou si la forme stockee a change.
- Import en echec: cartes et noms de recherche existants conserves.
- Controle sur un vrai fichier avec `BULK_FILE` (hors CI).

### 6.3 Auth + routes protegees
- Register puis login retourne un JWT exploitable.
- Route protegee sans token: 401.
- Route protegee avec token invalide/expire: 401.
- Route protegee avec token valide: 200.
- Rate limit sur `register`/`login`: 429 au-dela du seuil, non contournable avec un faux `X-Forwarded-For`.
- CORS: origine non configuree refusee.
- Isolation utilisateur: un user ne lit/modifie pas l'inventaire d'un autre.

### 6.4 Jeu temps reel (WebSocket + Mongo)
- Connexion WS, creation salle, join second joueur.
- Commande valide: event recu par les deux clients selon leur vue, `seq` monotone.
- Pioche: le joueur voit la carte, l'adversaire voit seulement le changement de nombre (verifie sur les octets recus, reprise et snapshot compris).
- Ack de commande recu par l'emetteur.
- Idempotence: renvoi meme commande => pas de doublon en base.
- Reconnexion avec `last_seq`: rattrapage des events manquants.
- Reconnexion sans `last_seq`: reception snapshot complet.
- Ping/pong/timeout: deconnexion detectee proprement.

### 6.4 bis Horde
- Rejeu: memes graines et memes actions donnent les memes commandes, les memes explications et la meme memoire, y compris depuis le journal.
- Regulation: une perte de PV rapide fait baisser la vague, des tours calmes la font monter.
- Partie complete contre un joueur scripte, avec arret du moteur, de la horde et du serveur au milieu d'un tour.
- Trois joueurs ensemble: cinq demandes simultanees pour deux places, tous attendus avant chaque suite.
- Horde arretee: la commande est refusee, rien n'est ecrit, et la meme commande passe au retour.
- Personne a la table: la horde attend.
- Cartes de la horde limitees a la version des regles.

### 6.5 Protobuf / contrats
- Encodage puis decodage des messages `Command`, `Event`, `Snapshot`, `Ack`, `Error`.
- Champs obligatoires presents (`game_id`, `player_id`, `seq`, `event_id`, `client_cmd_id`, `ts` selon message).
- Rejet des messages malformes.
- Compatibilite avant/arriere sur fixtures golden (quand le schema evolue).

### 6.6 Deploiement local (smoke integration)
- `docker compose up -d --build` demarre `caddy`, `api`, `mongo`.
- `GET /healthz` retourne OK quand Mongo est pret, une erreur quand Mongo est arrete.
- Acces via Caddy en HTTPS; port `8080` non joignable depuis une autre machine.
- Sauvegarde puis restauration sur une base vide: donnees identiques.
- Persistance: donnees conservees apres redemarrage des conteneurs.
- Mongo non expose publiquement (port non mappe sur l'hote, sauf profil debug explicite).

## 7. Tests fonctionnels

But: valider les parcours metier du point de vue utilisateur/API.

Mode d'execution: ces scenarios servent de cible test-first. Pour chaque increment, automatiser d'abord le scenario (ou le sous-scenario) concerne (test API, integration, ou test UI avec mocks), verifier le RED, puis implementer. Les scenarios marques "appareil reel" (scan camera/OCR) sont valides en smoke manuel apres le flux automatise mocke.

### 7.1 Fonctionnels API (backend)

#### F1 - Inscription et connexion
1. Register avec email/mot de passe valides.
2. Login avec les memes identifiants.
Resultat: compte cree, JWT recu, appels authentifies possibles.

#### F2 - Ajout manuel d'une carte
1. Resolve `set + collector_number (+ lang)`.
2. Confirmer la carte retournee.
3. Ajouter a la collection (quantite, etat, langue, finish).
Resultat: carte visible dans la collection avec visuel officiel et prix.

#### F3 - Mise a jour et suppression inventaire
1. Modifier quantite/etat/finish.
2. Supprimer l'entree.
Resultat: collection et valeur totale mises a jour correctement.

#### F4 - Valeur de collection
1. Ajouter plusieurs variantes (foil/nonfoil, prix connu/manquant).
Resultat: total calcule correctement, prix estimes et cartes sans prix comptes dans la reponse.

#### F5 - Gestion de deck
1. Creer un deck.
2. Ajouter/retirer des cartes (main/side/maybe/commander).
3. Exporter puis reimporter.
Resultat: deck conserve, round trip coherent, stats calculees.

#### F6 - Partie sandbox a 2 joueurs
1. Joueur A cree une salle et charge un deck.
2. Joueur B rejoint.
3. Actions: shuffle, draw, move, tap, counters, changement PV.
4. Joueur B se deconnecte puis se reconnecte.
Resultat: vues coherentes des deux cotes (information cachee masquee), reprise correcte apres reconnexion.

### 7.2 Fonctionnels UI (front)

#### U1 - Login
- Identifiants invalides: message d'erreur clair.
- Identifiants valides: acces a la collection.

#### U2 - Ajout manuel (sans scan)
- Saisie set/numero/langue -> resolution -> ecran confirmation -> ajout.
- Cas carte introuvable: message et possibilite de corriger.

#### U3 - Collection
- Liste affiche visuel, nom, set, numero, quantite, etat, finish, langue, prix.
- Edition/suppression depuis le detail.

- Tri et filtres, gardes une fois replies; affichage en images memorise; fiche depliable.
- Menu: de chaque partie vers chaque autre, absent avant la connexion. Sur 360 px de large, rien ne sort de l'ecran (smoke manuel).

#### U4 - Scan photo (mobile)
- Scan d'une carte lisible -> OCR propose set/numero/nom.
- Ecran de confirmation obligatoire avant ajout.
- OCR douteux/illisible: fallback recherche manuelle/import photo.

#### U5 - Deck builder
- Recherche carte, ajout au deck, changement quantites/board.
- Affichage stats (mana/types/couleurs/valeur estimee).
- Depuis la collection: nouveau deck ou deck existant, une ligne par impression, emplacement choisi, filtres, cartes manquantes signalees sauf terrains de base.
- Carte selectionnee: image, type, cout, texte, force et endurance ou loyaute, edition, dans la langue de la carte.

#### U6 - Table de jeu
- Deux clients voient les memes actions en temps reel, sauf l'information cachee.
- Reconnexion restaure l'etat de la partie.

### 7.3 Parcours de non regression prioritaires
- Resolve carte: langue demandee, repli, carte absente, prix estime.
- Unicite variante inventaire (pas de doublon).
- Idempotence ajout collection et commande jeu (pas de double action).
- Aucune fuite d'information cachee en partie.
- Reprise WS apres coupure.
- Calcul valeur collection avec prix manquants.

## 8. Donnees de test et fixtures

- Jeu de cartes fixe (fixtures JSON) couvrant:
  - carte standard;
  - carte double-face (images par face);
  - meme carte en `fr` (sans prix) et `en` (avec prix);
  - carte sans prix EUR;
  - carte foil/nonfoil;
  - nom avec caracteres speciaux/accents;
  - collector number non numerique (ex: `123a`).
- Fixtures OCR: textes bruts realistes (propres et bruites).
- Fixtures Protobuf: messages valides/invalides + golden binaries.
- Comptes test: `user_a`, `user_b` (isolation des donnees).
- Base Mongo de test jetable: prefixe `mtg_test_*` ou base ephemere par run.

## 9. Environnements d'execution

- Local dev: unitaires en continu pendant le dev.
- Local integration: Docker Compose avec Mongo (et API) pour suites integration/fonctionnelles API.
- CI (quand ajoutee): job `unit` puis job `integration` (Mongo service), puis smoke docker.
- Mobile: tests scan sur appareil reel (Android prioritaire) car camera/OCR dependent du materiel.

Ordre d'execution recommande:
1. `go test ./...` (rapide)
2. `go test -tags=integration ./...` (Mongo + mocks HTTP)
3. tests front unitaires
4. smoke docker compose + parcours fonctionnels critiques

## 10. Criteres d'entree / sortie

### Criteres d'entree
- Code compile (`go build ./...`, build front).
- Dependances de test disponibles (Go modules, Mongo test, fixtures).
- Variables d'env de test definies.

### Criteres de sortie (MVP)
- 100% des tests unitaires et d'integration passent.
- 100% des parcours fonctionnels critiques (F1-F6, U1-U4) valides.
- Aucun bug bloquant sur: resolution carte, ajout collection, auth, reprise partie.
- Couverture cible serveur: >= 70% sur packages metier (`cards`, `collection`, `decks`, `game`); pas de seuil bloquant sur glue code.
- Procedure backup/restauration Mongo testee au moins une fois.

## 11. Matrice par phase du plan

- Phase 2 (DB/index): 5.1-5.2, 6.1 (contraintes/index), 6.6 (healthz, persistance, sauvegarde/restauration).
- Phase 3 (API catalogue/collection): 5.1-5.5, 6.1-6.3, 7.1 F1-F4.
- Phase 4 (front collection sans scan): 5.8-5.9, 7.2 U1-U3.
- Phase 5 (scan): prototype OCR sur vraies cartes (des la phase 3), 5.8, 7.2 U4, tests appareil reel.
- Phase 6 (deck builder): 5.6, 7.1 F5, 7.2 U5.
- Phase 7 (jeu temps reel): 5.7, 6.4-6.5, 7.1 F6, 7.2 U6.
- Phase 7b (Horde): 6.4 bis.
- Phase 9 (moteur de regles): 5.10, 5.11 et `docs/ENGINE.md` section 11.
- Phase 8 (durcissement): non regression complet + smoke deploy + backup/restauration.

## 12. Livrables test

- Ce document: `docs/TEST_PLAN.md`.
- Fixtures front et fausse API: `app/src/testing/`.
- Tests Go: `*_test.go` a cote du code + suites `integration` taggees.
- Tests front: `app/src/__tests__/`.
- Rapport couverture Go: `server/cover.out` (artefact local/CI).
