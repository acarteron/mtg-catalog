import type { Item } from '@/api/client';

export type Call = { method: string; host: string; path: string; query: URLSearchParams; body: any; key: string | null; token: string | null };
type Answer = { status: number; body?: unknown } | 'offline';

export const failure = (status: number, code: string, more = {}): Answer => ({ status, body: { error: { code, message: code, ...more } } });

// A stand-in for the HTTP API: routes answer, calls are kept.
export function fakeServer(items: Item[] = []) {
  const calls: Call[] = [];
  const routes: Record<string, (c: Call) => Answer> = {
    'GET /healthz': () => ({ status: 200, body: { ok: true } }),
    'POST /api/auth/login': (c) =>
      c.body.password === 'right password'
        ? { status: 200, body: { token: 'token-1', expires_at: '2027-01-22T00:00:00Z', user: { id: 'u', email: c.body.email } } }
        : failure(401, 'invalid_credentials'),
    'GET /api/collection': () => ({ status: 200, body: { items, next_cursor: null } }),
    'GET /api/collection/value': () => ({
      status: 200,
      body: { total_eur_cents: 494, copies: 2, estimated_copies: 2, unpriced_copies: 0 },
    }),
  };
  global.fetch = jest.fn(async (input: any) => {
    const r = typeof input === 'string' ? new Request(input) : (input as Request);
    const url = new URL(r.url);
    const text = await r.text();
    const call: Call = {
      method: r.method, host: url.host, path: url.pathname, query: url.searchParams, body: text ? JSON.parse(text) : null,
      key: r.headers.get('Idempotency-Key'), token: r.headers.get('Authorization'),
    };
    calls.push(call);
    const route = routes[`${call.method} ${call.path}`];
    const answer = route ? route(call) : failure(404, 'item_not_found');
    if (answer === 'offline') throw new TypeError('Network request failed');
    return new Response(answer.body === undefined ? null : JSON.stringify(answer.body), {
      status: answer.status, headers: { 'Content-Type': 'application/json' },
    });
  }) as any;
  return { calls, routes, sent: (route: string) => calls.filter((c) => `${c.method} ${c.path}` === route) };
}
