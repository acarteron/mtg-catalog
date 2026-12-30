# Comptes

Toutes les commandes se lancent depuis `deploy/`, sur la machine qui heberge l'application, une fois celle-ci demarree (`docker compose up -d`).

## Creer un compte

```sh
docker compose exec api /api user add toi@exemple.fr
```

La commande demande deux fois le mot de passe (10 a 200 caracteres), sans l'afficher. Attendu: `account created: toi@exemple.fr`. Aucun code d'invitation n'est necessaire.

Tous les comptes ont les memes droits: il n'y a pas de role administrateur. L'administration se fait par ces commandes.

## Changer son mot de passe

Dans l'application: Parametres, puis "Changer de mot de passe". Il faut le mot de passe actuel.

## Mot de passe oublie

Le serveur n'envoie pas d'e-mail. Il cree un code, a donner a la personne:

```sh
docker compose exec api /api user reset toi@exemple.fr
```

Elle le saisit dans l'application, sur l'ecran de connexion, avec "Mot de passe oublie ?", et choisit son nouveau mot de passe. Le code marche une seule fois, pendant 24 heures; en creer un autre annule le precedent. Avant de le donner, s'assurer que la demande vient bien de cette personne.

Sans passer par l'application, choisir directement le nouveau mot de passe:

```sh
docker compose exec api /api user password toi@exemple.fr
```

Attendu: `password changed: toi@exemple.fr`. Les appareils deja connectes le restent jusqu'a l'expiration de leur jeton (30 jours). Pour deconnecter tout le monde tout de suite, changer `JWT_SECRET` dans `.env`, puis `docker compose up -d`.

## En cas d'erreur

| Message | Cause |
|---|---|
| `email already registered` | Un compte existe deja avec cet e-mail |
| `user not found` | Aucun compte avec cet e-mail |
| `invalid request: email` | E-mail mal forme |
| `the password must have 10 to 200 characters` | Mot de passe trop court ou trop long |
| `the two passwords differ` | Les deux saisies different: recommencer |

## Laisser d'autres personnes s'inscrire elles-memes (facultatif)

Les inscriptions sont fermees par defaut. Un code d'invitation les ouvre: toute personne qui le connait peut creer un compte.

```sh
sed -i '/^REGISTRATION_INVITE_CODE=/d' .env
printf '\nREGISTRATION_INVITE_CODE=%s\n' "$(openssl rand -hex 16)" >> .env
docker compose up -d
grep REGISTRATION .env
```

Relancer ces commandes remplace le code. Un code choisi a la main ne doit contenir ni espace, ni guillemet, ni `$`, ni `#`, que Docker Compose interprete. Ne jamais commiter `.env` (git l'ignore deja).

L'inscription passe par `POST /api/auth/register`; l'ecran correspondant arrive avec l'application (phase 4).

Pour refermer les inscriptions, sans effet sur les comptes existants:

```sh
sed -i '/^REGISTRATION_INVITE_CODE=/d' .env
docker compose up -d
```
