# Plan - App MTG (catalogue + deck building + table de jeu)

## Objectif

Construire une application auto-hebergee pour:
- cataloguer des cartes MTG a partir d'une photo (reconnaissance, visuel officiel, prix, quantite, etat, langue, foil);
- synchroniser la collection sur plusieurs appareils;
- construire des decks en ligne;
- jouer en mode "table virtuelle" temps reel (sandbox manuel, sans moteur de regles MTG complet).

## Principes

- **Fiabilite et rapidite a l'execution avant vitesse de dev**: serveur autoritaire, contrats types (Protobuf), donnees indexees, cache local Scryfall.
- **Client leger**: l'OCR se fait sur le telephone; le serveur gere Scryfall, cache, prix, collection, decks et parties.
- **Auto-heberge Docker**: deploiement reproductible via `docker compose`.
- **Identification carte fiable**: priorite a `set + collector_number (+ lang)`; le nom sert de fallback. L'identifiant stable est `scryfall_id`.
- **Pas de moteur de regles MTG complet**: le mode jeu est une sandbox manuelle (les joueurs appliquent les regles). Thalweg peut servir pour de l'aide/IA explicable (directives), pas pour valider la legalite des coups MTG.
- **Test-first a chaque etape**: avant tout code de comportement, ecrire/mettre a jour les tests (voir `docs/TEST_PLAN.md`), les lancer et constater l'echec attendu (RED), puis implementer le minimum pour passer au vert (GREEN), puis refactorer. Le scaffolding pur est cadre par un smoke test (build/healthcheck). Pas de reseau Scryfall reel en test auto, horloge/RNG injectables, Mongo de test jetable.

## Stack cible

- **Front**: Expo (React Native) + TypeScript + Expo Router (mobile + web PC).
- **Scan**: `expo-camera` + OCR local ML Kit (development build Expo, pas Expo Go).
- **Back-end**: Go.
  - HTTP/JSON pour auth, collection, cartes, decks.
  - WebSocket binaire + Protobuf pour le temps reel (jeu).
- **DB**: MongoDB (volume Docker persistant).
- **Infra**: Caddy (TLS/HTTPS) en reverse proxy.
- **Donnees cartes**: Scryfall (lookup, visuels officiels, prix) avec cache Mongo + import bulk pour rafraichir les prix.
- **Client jeu (test)**: Unity, sur le meme protocole WebSocket binaire + Protobuf. gRPC bidi possible seulement si cible 100% native (pas web).

## Structure du repo

```text
/mtg
  /app        # Expo (mobile + web)
  /server     # Go (API + WS jeu)
  /proto      # Contrats Protobuf (jeu / events)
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
- `_id` (scryfall_id) ou champ unique `scryfall_id`
- `name`, `printed_name`
- `set`, `collector_number`, `lang`
- `finishes` / infos d'edition utiles
- `image_uris`
- `prices` (eur, eur_foil, usd, usd_foil, etc.)
- `updated_at`

Index:
- unique `{ scryfall_id: 1 }`
- lookup `{ set: 1, collector_number: 1, lang: 1 }`

### `user_inventory`
- `_id`
- `user_id`
- `scryfall_id`
- `quantity`
- `condition` (`NM`, `LP`, `MP`, `HP`, `DMG`)
- `language`
- `finish` (`nonfoil`, `foil`, `etched`, ...)
- `purchase_price_eur` (optionnel)
- `tags` (optionnel)
- `created_at`, `updated_at`

Index:
- unique `{ user_id: 1, scryfall_id: 1, finish: 1, condition: 1, language: 1 }`
- liste `{ user_id: 1, updated_at: -1 }`

### `decks`
- `_id`
- `user_id`
- `name`
- `format`
- `cards`: `[{ scryfall_id, qty, board }]` (`main`, `side`, `maybe`, `commander`)
- `created_at`, `updated_at`

Index:
- `{ user_id: 1, updated_at: -1 }`

### `game_events` (phase jeu)
- `game_id`
- `seq` (monotone par partie)
- `event_id` (unique)
- `type`
- `payload`
- `ts`
- `actor_id`

Index:
- unique `{ game_id: 1, seq: 1 }`
- unique `{ game_id: 1, event_id: 1 }`

### `game_snapshots` (phase jeu)
- `game_id`
- `seq`
- `state`
- `ts`

## Etat d'avancement (2026-12-21)

- Phase 0 (Cadrage): fait. Mono-repo cree (`app/`, `server/`, `proto/`, `deploy/`), conventions figees dans le plan, `docs/TEST_PLAN.md` redige, skill `test-first` ajoute.
- Phase 1 (Infra Docker): fait (smoke test). `deploy/docker-compose.yml`, `deploy/Caddyfile`, `deploy/.env.example`, `deploy/smoke.sh` et `server/Dockerfile` en place. Smoke test OK (`docker compose up -d --build` + `GET /healthz` => `{"ok":true}`).
- Phase 2 (DB/index): en cours (partiel). Tests-first ecrits puis implementation minimale faite pour `server/internal/normalize` (unitaires verts) et `server/internal/db` (connexion Mongo + `EnsureIndexes` + test integration index/contraintes). Integration Mongo validee via conteneur Docker sur `deploy_default` (GREEN). Reste: brancher `EnsureIndexes`/connexion Mongo au demarrage API (readiness/healthcheck Mongo), validation schema Mongo (optionnel), procedure backup/restauration.
- Phase 3+ : a faire.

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
- Mettre en place sauvegarde Mongo planifiee + procedure de restauration testee.

**Tests first (avant implementation)**:
- Ecrire tests integration Mongo: creation des index attendus + contraintes d'unicite (users, cards_cache, user_inventory, game_events).
- Ecrire tests unitaires des regles de normalisation (set/langue/finish/condition).
- Verifier RED (tests echouent), implementer la connexion/index/normalisation, puis GREEN.

**Sortie**: DB prete, indexes en place, backup/restauration documentes, tests d'index/normalisation verts.

### Phase 3 - API Go catalogue/collection
**But**: coeur metier testable sans UI.
- Auth:
  - `POST /api/auth/register`
  - `POST /api/auth/login` (JWT)
- Cartes:
  - `POST /api/cards/resolve` (input: `set`, `collector_number`, `lang?`, `name?`)
- Collection:
  - `GET /api/collection`
  - `POST /api/collection` (upsert)
  - `PATCH /api/collection/:id`
  - `DELETE /api/collection/:id`
  - `GET /api/collection/value`
- Logique `resolve`:
  - lookup cache Mongo;
  - fallback Scryfall API (`/cards/{set}/{number}/{lang}` puis fallback);
  - validation/normalisation;
  - ecriture cache;
  - reponse avec visuel officiel + prix.
- Fiabilite/perf:
  - timeouts contextuels Mongo/Scryfall;
  - `User-Agent` Scryfall explicite;
  - rate limit sortant + retry borne;
  - cache prix avec `updated_at`;
  - job d'import bulk Scryfall pour rafraichir les prix (cron).

**Tests first (avant implementation)**:
- Ecrire tests unitaires: normalisation, resolve (cache hit/miss, fallback, erreurs), auth/JWT, upsert collection, calcul valeur.
- Ecrire tests integration: routes HTTP + Mongo reel, Scryfall mock HTTP (pas de reseau reel), auth/protection routes, isolation user.
- Verifier RED par cas, puis implementer endpoint par endpoint jusqu'au GREEN.

**Sortie**: API testee (tests Go unitaires + integration + curl), CRUD collection fonctionnel.

### Phase 4 - Front Expo collection (sans scan)
**But**: valider le flux metier avant OCR.
- Ecrans: Login, Collection, Detail carte, Ajout manuel.
- Flux manuel: saisie `set + numero` -> resolve -> confirmation -> ajout (quantite/etat/langue/finish).
- TanStack Query (cache/retry/invalidation), Zustand (etat UI local).
- Gestion reseau fragile: mutations en file d'attente/retry.
- Version web Expo pour gestion confortable sur PC.

**Tests first (avant implementation)**:
- Ecrire tests unitaires front: parsing/normalisation saisie, mapping etat/finish/langue, calcul valeur affichee.
- Ecrire tests composants/hooks: formulaire ajout, ecran confirmation, etats loading/erreur, invalidation cache apres mutation (API mockee).
- Verifier RED, puis implementer les ecrans/flux jusqu'au GREEN.

**Sortie**: collection utilisable et synchronisee sur mobile/PC, tests front des flux critiques verts.

### Phase 5 - Scan photo mobile
**But**: saisie rapide et fiable.
- Ecran Scan mobile (camera + cadre).
- OCR local ML Kit.
- Parser prioritaire: ligne bas de carte (`SET`, `collector_number`); nom en fallback.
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
- Recherche cartes via cache/Scryfall (autocompletion).
- Import/export texte (format MTG Arena).
- Validation basique par format (nombre de cartes, copies, legalite Scryfall) en avertissement.
- Stats deck: courbe de mana, types, couleurs, valeur estimee.

**Tests first (avant implementation)**:
- Ecrire tests unitaires: regles deck (boards, copies, tailles), import/export Arena (round trip), stats.
- Ecrire tests integration API: CRUD deck + isolation utilisateur.
- Ecrire tests UI deck builder (mock API) pour ajout/retrait/quantites/boards.
- Verifier RED puis GREEN par increment.

**Sortie**: decks editables/synchronises sur tous les appareils, regles et CRUD couverts par tests.

### Phase 7 - Mode jeu temps reel (sandbox manuel)
**But**: jouer en ligne de facon fiable, sans moteur de regles complet.
- Protocole temps reel: **WebSocket binaire + Protobuf**.
  - Messages types: `Command`, `Event`, `Snapshot`, `Ack`, `Error`.
  - Champs: `game_id`, `player_id`, `seq`, `event_id`, `client_cmd_id`, `ts`.
- Serveur Go autoritaire (ordre deterministe par salle):
  - valide les actions minimales (appartenance carte, zone source valide, tour de parole optionnel);
  - applique l'action;
  - incremente `seq`;
  - journalise (`game_events`);
  - diffuse l'event.
- Fiabilite:
  - ack par commande;
  - idempotence via `event_id/client_cmd_id`;
  - reprise via `last_seq` ou snapshot complet;
  - ping/pong + timeouts + reconnexion;
  - snapshots periodiques.
- Actions sandbox: creer/rejoindre salle, charger deck, shuffle (seed serveur), draw, move, tap/untap, counters, points de vie, de/piece, chat, undo limite (optionnel).
- Client jeu MVP: **Unity (decision prise pour test)**.
  - Cible initiale: PC natif (Linux/Windows/macOS) pour valider l'ergonomie de table; mobile ensuite.
  - Le client Unity gere le rendu plateau/interaction; il appelle l'API Go (auth, decks) et le WS jeu.
  - Le serveur Go reste autoritaire (validation minimale, ordre des events, snapshots, reconnexion).
  - WebGL Unity possible plus tard, mais lourd; pas prioritaire pour le MVP.

**Tests first (avant implementation)**:
- Ecrire tests unitaires moteur salle: validation action, seq monotone, idempotence, replay/snapshot, shuffle seedee deterministe.
- Ecrire tests integration WS+Mongo: 2 clients, ack, diffusion, reprise `last_seq`/snapshot, deconnexion/reconnexion.
- Ecrire tests contrat Protobuf (encode/decode + fixtures golden) avant de brancher le client.
- Verifier RED puis GREEN par increment (protocole -> moteur -> WS -> client).

**Sortie**: 2 joueurs jouent en sandbox, se reconnectent, retrouvent l'etat, invariants temps reel couverts par tests.

### Phase 8 - Durcissement production perso
**But**: stabilite, securite, recuperation.
- Auth robuste (hash, expiration JWT, rotation secret), CORS strict, rate limit.
- Sauvegardes Mongo planifiees + test de restauration.
- Logs structures + metriques (latence resolve, erreurs Scryfall, WS reconnects, latence actions jeu).
- Tests:
  - Go: unitaires/integration (resolve, cache, inventaire, protocole jeu, idempotence).
  - Front: tests des flux critiques (ajout manuel, scan, collection, deck).
  - Charge: rafale d'actions sur une salle.
- Observabilite Scryfall (compteurs, backoff, alertes erreurs/quota).

**Tests first (avant implementation)**:
- Ajouter d'abord les tests de securite/robustesse manquants (expiration JWT, rate limit, CORS, timeouts, retries bornes).
- Ajouter un test de charge leger (rafale actions salle) et un smoke test backup/restauration.
- Verifier RED puis GREEN; conserver la suite complete en non regression.

**Sortie**: service auto-heberge stable, sauvegarde, diagnosticable, suite de non regression en place.

## Ordre d'execution recommande

1. Phases 0 -> 1 -> 2 -> 3 -> 4 (catalogue utilisable, valeur immediate).
2. Phase 5 (scan photo).
3. Phase 6 (deck builder).
4. Phase 7 (sandbox temps reel).
5. Phase 8 en continu (des la phase 1 pour logs/sauvegardes de base).

## Decisions a prendre

- Portee langue/foil au MVP (inventaire simple ou par variante complete).
- Mode multi-utilisateur des le debut ou mono-utilisateur avec auth simple.
- Hebergement: machine locale, VPS, ou NAS (impact TLS/reseau/sauvegardes).

## Decisions prises

- Client jeu: **Unity** pour le test de la partie jeu (cible initiale PC natif), avec protocole WebSocket binaire + Protobuf vers le back-end Go.

## Notes

- Les prix Scryfall sont des prix de marche par edition/finish, pas des prix ajustes selon l'etat. L'etat est stocke pour la gestion de collection.
- Respecter les conditions d'usage Scryfall: User-Agent identifie, requetes raisonnables, cache.
- Pour un "moteur de regles MTG complet", l'integration d'un moteur existant ou un developpement maison serait un projet separe beaucoup plus lourd; hors MVP.
