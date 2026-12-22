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

### 2. Mettre un vrai contact dans `SCRYFALL_USER_AGENT`

Scryfall demande un client identifiable. Dans `deploy/.env`, remplacer `you@example.com` par une adresse ou une URL de contact. Elle sera envoyee a Scryfall a chaque requete.

- [ ] Contact renseigne.

### 3. Relancer et verifier

```sh
./smoke.sh
```

Attendu: `api: {"ok":true}` puis `caddy (https): {"ok":true}`.

- [ ] Les deux lignes sont OK.

### 4. Integrer la branche

```sh
git switch main
git merge --ff-only phase-2-et-moteur
git push
```

- [ ] `main` a jour.

### 5. Verifier l'espace disque

La phase 3 importe toutes les cartes dans toutes les langues. Le fichier Scryfall fait environ 220 Mo compresse (decembre 2026). Il faut y ajouter la base Mongo et 14 jours de sauvegardes, qui contiendront aussi les cartes. Prevoir 15 Go libres par prudence; la taille reelle sera mesuree au premier import.

- [ ] Espace suffisant sur le disque qui porte `deploy/`.

## Avant d'enregistrer de vraies cartes

- [ ] Choisir ou copier `deploy/backups/` (autre machine, disque externe, stockage distant). Les archives sont aujourd'hui sur le meme disque que la base.
- [ ] Automatiser cette copie. Les fichiers appartiennent a root.
- [ ] Faire une restauration d'essai dans `mtg_check` (voir `deploy/README.md`).

## Avant la phase 4 (application mobile et web)

- [ ] Decider de l'hebergement: machine locale, VPS ou NAS. Sur x86, le processeur doit supporter AVX: `grep -c avx /proc/cpuinfo` doit afficher plus de 0.
- [ ] Choisir un nom de domaine et le mettre dans `SITE_ADDRESS`. Les telephones ne reconnaissent pas le certificat local de `localhost`.

## Utile des maintenant, sans bloquer

- [ ] Reunir une trentaine de vraies cartes pour l'essai de lecture par photo: recentes, foil, francaises, anciennes sans numero imprime.
- [ ] Exporter une ou deux listes de deck (format Arena, `4 Nom de carte` par ligne, noms anglais). Elles serviront a choisir les prochaines tournures du parseur (`rules/README.md`).
