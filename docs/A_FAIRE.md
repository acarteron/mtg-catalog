# A faire a la main avant la phase 3

Ce que le code ne peut pas faire a votre place. Cocher au fur et a mesure.

## Obligatoire

### 1. Creer `deploy/.env`

Sans ce fichier, `docker compose` refuse de demarrer.

```sh
cd deploy
cp .env.example .env
sed -i "s/^JWT_SECRET=.*/JWT_SECRET=$(openssl rand -hex 32)/" .env
```

- [ ] Fichier cree. Il est ignore par git: ne jamais le commiter.
- [ ] Une copie de `JWT_SECRET` gardee dans un gestionnaire de mots de passe. Le changer deconnectera tous les utilisateurs.

### 2. Relancer et verifier

```sh
./smoke.sh
```

Attendu: `api: {"ok":true}` puis `caddy (https): {"ok":true}`.

- [ ] Les deux lignes sont OK.

### 3. Integrer la branche

```sh
git switch main
git merge --ff-only phase-2-et-moteur
git push
```

- [ ] `main` a jour.

### 4. Verifier l'espace disque

Mesure du 2026-12-23, catalogue complet: environ 180 Mo pour la base, 65 Mo par sauvegarde (soit 1 Go pour 14 jours) et 220 Mo temporaires pendant l'import. Prevoir 5 Go libres.

- [ ] Espace suffisant sur le disque qui porte `deploy/`.

## Avant d'enregistrer de vraies cartes

- [ ] Creer son compte: voir `docs/COMPTES.md`.
- [ ] Choisir ou copier `deploy/backups/` (autre machine, disque externe, stockage distant). Les archives sont aujourd'hui sur le meme disque que la base.
- [ ] Automatiser cette copie. Les fichiers appartiennent a root.
- [ ] Faire une restauration d'essai dans `mtg_check` (voir `deploy/README.md`).

## Avant d'utiliser l'application sur telephone

La version web marche deja sur la machine qui heberge le serveur: https://localhost (le navigateur demande une fois d'accepter le certificat local).

Pour un essai local sur telephone, sans rien acheter: voir "Local network" dans `deploy/README.md`.

- [ ] Pour l'application Android: activer le debogage USB sur le telephone et le brancher au PC (construction: `app/README.md`).

- [ ] Decider de l'hebergement: machine locale, VPS ou NAS. Sur x86, le processeur doit supporter AVX: `grep -c avx /proc/cpuinfo` doit afficher plus de 0.
- [ ] Decider de l'acces des telephones: reseau prive (Tailscale) ou nom de domaine public.
- [ ] Avec un domaine: le choisir et le mettre dans `SITE_ADDRESS`. Les telephones ne reconnaissent pas le certificat local de `localhost`.

## Avant d'essayer le jeu (phase 7)

- [ ] Liberer de la place: Unity demande environ 9 Go, 13 Go avec Android, plus 6 Go environ pendant l'installation. Il en restait 15 le 2026-12-29.
- [x] Installer Unity Hub, se connecter avec un compte Unity (licence Personal, gratuite sous conditions de revenus: https://unity.com/products/unity-personal) et installer la version 6000.7.1f1. Cocher "Android Build Support" pour la tablette.
- [x] Redeployer le serveur (`deploy/smoke.sh`): il lui faut le nouveau service `engine`.
- [ ] Creer un second compte pour l'adversaire automatique, puis suivre `game/README.md`.
- [ ] Noter ce qui ne va pas a l'ecran, et le resultat du "Test de fluidite" sur la tablette.

## Pour jouer contre la Horde (phase 7b)

- [x] Preparer les sources, dont celles d'Estran (acces GitHub requis): `horde/vendor.sh`. Le dossier `horde/vendor/` reste sur la machine, il est ignore par Git.
- [x] Ajouter `COMPOSE_PROFILES=horde` dans `deploy/.env`, puis relancer `deploy/smoke.sh`.
- [ ] Jouer une partie seul et noter si la horde est trop forte ou trop faible. Les reglages sont dans `horde/content/` et dans `horde/src/wave.rs`.
- [ ] Avant de donner l'image Docker ou le programme a quelqu'un: choisir la licence d'Estran.

## Utile des maintenant, sans bloquer

- [ ] Reunir une trentaine de vraies cartes pour l'essai de lecture par photo: recentes, foil, francaises, anciennes sans numero imprime.
- [ ] Exporter une ou deux listes de deck (format Arena, `4 Nom de carte` par ligne, noms anglais). Elles serviront a choisir les prochaines tournures du parseur (`rules/README.md`).
