# Deploy

Docker Compose deployment for the MTG app: Caddy (web app and HTTPS), API, game engine, Mongo and a daily backup.

## First start

```sh
cd deploy
cp .env.example .env
openssl rand -hex 32   # paste it as JWT_SECRET in .env
docker compose up -d --build
```

The API refuses to start without a real `JWT_SECRET`. It listens on `127.0.0.1:8080` only: other machines go through Caddy (HTTPS).

The web app is at https://localhost. The browser warns once about the certificate, which Caddy signs itself; with a domain in `SITE_ADDRESS` it gets a public one. After a change in `app/`: `docker compose up -d --build caddy`.

### Local network

To try the app from another device at home, in `.env`:

```sh
SITE_ADDRESS=localhost, http://
```

Then `docker compose up -d`. The other device opens `http://ADDRESS_OF_THIS_MACHINE`, which is also the server address to give the app. Passwords cross the network unencrypted: only for tests, on a network you trust. A firewall may have to let port 80 through.

An app served from elsewhere (development server, another machine) can only reach this API if its origin is in `CORS_ORIGINS`.

`GET /healthz` returns 200 when Mongo answers, 503 otherwise.

## Accounts

```sh
docker compose exec api /api user add you@example.com
docker compose exec api /api user password you@example.com
docker compose exec api /api user reset you@example.com
```

The first creates an account, even while registration is closed; the second changes a forgotten password. Both ask for the password. The third gives a code, valid once and for 24 hours, with which someone else chooses a new password on the login screen. From a script, give it on the input: `docker compose exec -T api /api user add you@example.com < file`.

To let people register by themselves, set `REGISTRATION_INVITE_CODE` in `.env` and run `docker compose up -d`, then give the code to the people you invite. Empty it to close registration again: existing accounts keep working. In French: `../docs/COMPTES.md`.

After 20 attempts to register or log in, an address waits up to 15 minutes. Restarting the API clears the count.

## Card import

The API imports every Scryfall card (all languages, about 220 MB to download) at the first start, then once a week (`CARDS_SYNC_DAYS`) if the file changed. After a failure it tries again an hour later. Scryfall is free and needs no account. Follow it with:

```sh
docker compose logs -f api
```

To import now, for instance when a set comes out:

```sh
docker compose exec api /api sync
```

## Horde (optional)

Games against the horde need one more service, which is off by default: one of its sources is in a private repository. With access to it:

1. `../horde/vendor.sh`: copies the sources of its dependencies in `horde/vendor/`, which Git ignores.
2. `COMPOSE_PROFILES=horde` in `.env`, then `./smoke.sh`.

Do not give the image to anyone before the licence of that source is decided. Without the service, creating such a game answers `engine_unavailable`; everything else works.

## Game engine

The `engine` service decides what happens in a game. It has no network and keeps nothing: the API gives it the state each time, through a socket on the `engine_socket` volume. Restarting it loses nothing; without it, only the games stop. Restarting the API cuts the games for a moment, then the clients connect again by themselves.

## Tests

- `./smoke.sh`: starts the stack and checks `/healthz`, directly and through Caddy, and the web app. Without a `.env` it uses a secret for that run only.
- `./test.sh`: builds the engine (and the horde if `horde/vendor/` is there), then Go integration tests, backup and restore, in throwaway containers. It does not touch the stack or its data.

## Backups

The `backup` service writes one archive a day to `deploy/backups/` and keeps 14 days (`BACKUP_KEEP_DAYS`). It turns unhealthy when the last backup is older than 26 hours. Old archives are removed only after a successful backup.

**These archives are on the same disk as the database.** Copy them to another machine. They contain personal data (emails, password hashes) and belong to root.

One backup now:

```sh
docker compose exec backup sh /scripts/backup.sh
```

## Restore

Into a separate database first, to look at it:

```sh
docker compose exec backup sh /scripts/restore.sh FILE.archive.gz mtg_check
```

Then over the real one. `--replace` drops the current database, so make a backup first:

```sh
docker compose stop api
docker compose exec backup sh /scripts/restore.sh FILE.archive.gz --replace
docker compose start api
```
