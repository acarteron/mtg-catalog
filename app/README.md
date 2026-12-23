# App (Expo)

Expo (React Native + TypeScript) client. The web version is in use; phones come once they can reach the server (see `docs/A_FAIRE.md`).

## Status

Phase 4: server address, login, collection (list, filter, total value, offline copy), detail of a line, adding by number or by name, settings. In French and English. Not tried on a phone yet.

## Commands

- `npm ci`: install
- `npm test`: tests, on a fake API
- `npm run typecheck`
- `npm run api:types`: after a change of `server/openapi.yaml`, regenerate `src/api/schema.d.ts`
- `EXPO_PUBLIC_API_URL=http://127.0.0.1:8080 npm run web`: development server on port 8081. The variable only fills in the address asked at first. The API must allow it: `CORS_ORIGINS=http://localhost:8081` in `deploy/.env`.
- `npm run build:web`: static files in `dist/`. `deploy/docker-compose.yml` builds and serves them.

Add packages with `npx expo install NAME`, which picks the version that fits the SDK.

## Layout

- `src/app`: one file per screen (Expo Router)
- `src/api`: HTTP client typed from the OpenAPI contract, and the messages shown for its errors
- `src/lib`: logic without display: session, queries, local copy, formats
- `src/ui`: shared components
- `*.web.ts`: the browser variant of the file beside it

## Choices

- An addition keeps its `Idempotency-Key` until its content changes, so trying again never counts twice.
- Every word shown is in `src/lib/texts.ts`. A new language is one more object there; the compiler lists what is missing.
- Cards keep the language they were added in, whatever the language of the app.
- The local copy holds the list and the value only. It is read at startup, replaced as soon as the server answers, and erased at logout.
