import createClient from 'openapi-fetch';

import type { components, paths } from './schema';

type Schemas = components['schemas'];
export type Card = Schemas['Card'];
export type CardName = Schemas['CardName'];
export type Condition = Schemas['Condition'];
export type Finish = Schemas['Finish'];
export type Board = Schemas['Board'];
export type Deck = Schemas['Deck'];
export type DeckContent = paths['/api/decks']['post']['requestBody']['content']['application/json'];
export type DeckProblem = Deck['problems'][number];
export type Format = Schemas['Format'];
export type Item = Schemas['Item'];
export type Price = Schemas['Price'];
export type Value = paths['/api/collection/value']['get']['responses']['200']['content']['application/json'];
export type Recognition = paths['/api/cards/recognize']['post']['responses']['200']['content']['application/json'];
export type Addition = NonNullable<paths['/api/collection']['post']['requestBody']>['content']['application/json'];
export type Change = NonNullable<paths['/api/collection/{id}']['patch']['requestBody']>['content']['application/json'];
/** `unreachable`: no answer from the API, the request may or may not have been applied. */
export type ErrorCode = Schemas['Error']['error']['code'] | 'unreachable';

export class ApiError extends Error {
  constructor(
    readonly code: ErrorCode,
    readonly existingId?: string,
  ) {
    super(code);
  }
}

export const codeOf = (e: unknown): ErrorCode => (e instanceof ApiError ? e.code : 'internal');

let token: string | null = null;
let onExpired = () => {};
export function authorize(value: string | null, expired: () => void = () => {}) {
  token = value;
  onExpired = expired;
}

const patience = 30_000;

async function send(request: Request): Promise<Response> {
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), patience);
  try {
    if (token) request.headers.set('Authorization', `Bearer ${token}`);
    return await globalThis.fetch(request, { signal: stop.signal });
  } catch {
    throw new ApiError('unreachable');
  } finally {
    clearTimeout(timer);
  }
}

const clientOf = (server: string) => createClient<paths>({ baseUrl: server, fetch: send });
let http = clientOf('');

/** Chooses the server of the calls that follow. */
export function connectTo(server: string) {
  http = clientOf(server);
}

/** Whether an address is that of a server of this app, in working order. */
export async function probe(server: string): Promise<'ok' | 'down' | 'foreign' | 'unreachable'> {
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), 8000);
  try {
    // Without the token: this may be anyone's server.
    const response = await globalThis.fetch(`${server}/healthz`, { signal: stop.signal });
    const body = await response.json().catch(() => null);
    return typeof body?.ok !== 'boolean' ? 'foreign' : body.ok ? 'ok' : 'down';
  } catch {
    return 'unreachable';
  } finally {
    clearTimeout(timer);
  }
}

type Answer<T> = { data?: T; error?: unknown; response: Response };

async function answer<T>(sent: Promise<Answer<T>>): Promise<T> {
  const used = token;
  const { data, error, response } = await sent;
  if (response.ok) return data as T;
  const detail = (error as Schemas['Error'] | undefined)?.error;
  // A proxy answers for an API that is down, without our error format.
  if (!detail?.code) throw new ApiError(response.status >= 502 ? 'unreachable' : 'internal');
  // A late answer to an old token must not end a newer session.
  if (detail.code === 'unauthorized' && used === token) onExpired();
  throw new ApiError(detail.code, detail.existing_id);
}

export const api = {
  login: (email: string, password: string) => answer(http.POST('/api/auth/login', { body: { email, password } })),
  changePassword: async (email: string, current_password: string, new_password: string): Promise<void> => {
    await answer(http.POST('/api/auth/password', { body: { email, current_password, new_password } }));
  },
  resetPassword: (email: string, code: string, new_password: string) =>
    answer(http.POST('/api/auth/reset', { body: { email, code, new_password } })),
  resolve: (set: string, collector_number: string, lang: string) =>
    answer(http.POST('/api/cards/resolve', { body: { set, collector_number, lang } })),
  recognize: (lines: { text: string; top: number }[], lang: string) => answer(http.POST('/api/cards/recognize', { body: { lines, lang } })),
  search: async (q: string) => (await answer(http.GET('/api/cards/search', { params: { query: { q } } }))).results,
  printings: async (oracle_id: string, lang: string) =>
    (await answer(http.GET('/api/cards/{oracle_id}/printings', { params: { path: { oracle_id }, query: { lang } } }))).printings,
  decks: async () => (await answer(http.GET('/api/decks'))).decks,
  deck: (id: string) => answer(http.GET('/api/decks/{id}', { params: { path: { id } } })),
  createDeck: (body: DeckContent, key: string) =>
    answer(http.POST('/api/decks', { params: { header: { 'Idempotency-Key': key } }, body })),
  updateDeck: (id: string, version: number, body: DeckContent) =>
    answer(http.PUT('/api/decks/{id}', { params: { path: { id } }, body: { version, ...body } })),
  removeDeck: async (id: string): Promise<void> => {
    await answer(http.DELETE('/api/decks/{id}', { params: { path: { id } } }));
  },
  importDeck: (text: string, lang: string) => answer(http.POST('/api/decks/import', { body: { text, lang } })),
  exportDeck: async (id: string) => (await answer(http.GET('/api/decks/{id}/export', { params: { path: { id } } }))).text,
  collectionPage: (cursor?: string) =>
    answer(http.GET('/api/collection', { params: { query: { limit: 200, cursor } } })),
  value: () => answer(http.GET('/api/collection/value')),
  add: (body: Addition, key: string) =>
    answer(http.POST('/api/collection', { params: { header: { 'Idempotency-Key': key } }, body })),
  update: (id: string, body: Change) => answer(http.PATCH('/api/collection/{id}', { params: { path: { id } }, body })),
  remove: async (id: string): Promise<void> => {
    await answer(http.DELETE('/api/collection/{id}', { params: { path: { id } } }));
  },
};
