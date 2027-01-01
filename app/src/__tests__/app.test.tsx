import { act, fireEvent, screen, waitFor } from '@testing-library/react-native';
import { router } from 'expo-router';
import * as SecureStore from 'expo-secure-store';

import { deleteCopy, readCopy, writeCopy } from '@/lib/offline';
import { queryClient } from '@/lib/queries';
import { card, item } from '@/testing/fixtures';
import { open } from '@/testing/open';
import { toRow } from '@/lib/rows';
import { failure, fakeServer } from '@/testing/server';

const { device } = jest.requireMock('expo-localization');
const signedIn = () => SecureStore.setItemAsync('session', JSON.stringify({ token: 'token-1', email: 'a@example.com' }));
const type = (label: string, text: string) => fireEvent.changeText(screen.getByLabelText(label), text);
const type2 = async (label: string, text: string) => fireEvent.changeText(await screen.findByLabelText(label), text);
const press = (name: string | RegExp) => fireEvent.press(screen.getByRole('button', { name }));

beforeEach(async () => {
  Object.assign(device, { languageCode: 'fr' });
  await SecureStore.setItemAsync('server', 'http://api.test');
  await SecureStore.deleteItemAsync('language');
  // The same tries as in the app, without the wait.
  const { queries, mutations } = queryClient.getDefaultOptions();
  queryClient.setDefaultOptions({ queries: { ...queries, retryDelay: 5 }, mutations: { ...mutations, retryDelay: 5 } });
  queryClient.clear();
  await SecureStore.deleteItemAsync('session');
  await deleteCopy();
});

afterAll(() => queryClient.clear());

describe('login', () => {
  test('wrong password, then the right one', async () => {
    const server = fakeServer([item({})]);
    await open();
    await screen.findByLabelText('E-mail');
    await type('E-mail', 'a@example.com');
    await type('Mot de passe', 'wrong password');
    await press('Se connecter');
    expect(await screen.findByText('E-mail ou mot de passe incorrect.')).toBeTruthy();
    await type('Mot de passe', 'right password');
    await press('Se connecter');
    expect(await screen.findByText('Foudre')).toBeTruthy();
    expect(server.sent('GET /api/collection')[0].token).toBe('Bearer token-1');
  });

  test('an expired token leads back to the login', async () => {
    const server = fakeServer();
    server.routes['GET /api/collection'] = () => failure(401, 'unauthorized');
    await signedIn();
    await open();
    expect(await screen.findByText('Ta session a expiré, reconnecte-toi.')).toBeTruthy();
    expect(await SecureStore.getItemAsync('session')).toBeNull();
  });

  test('logging out removes the local copy', async () => {
    fakeServer([item({})]);
    await signedIn();
    await open();
    await screen.findByText('Foudre');
    await waitFor(async () => expect(await readCopy()).toContain('Foudre'), { timeout: 4000 });
    await fireEvent.press(screen.getByRole('link', { name: 'Paramètres' }));
    await fireEvent.press(await screen.findByRole('button', { name: 'Se déconnecter' }));
    await screen.findByLabelText('E-mail');
    // Longer than the delay before a copy is written.
    await act(() => new Promise((r) => setTimeout(r, 1500)));
    expect(await readCopy()).toBeNull();
    expect(await SecureStore.getItemAsync('session')).toBeNull();
  });
});

describe('password', () => {
  test('forgotten: a code gives another one, and logs in', async () => {
    const server = fakeServer([item({})]);
    server.routes['POST /api/auth/reset'] = (c) =>
      c.body.code === 'ABCD-EFGH-JKMN'
        ? { status: 200, body: { token: 'token-2', expires_at: '2027-01-22T00:00:00Z', user: { id: 'u', email: c.body.email } } }
        : failure(403, 'invalid_reset_code');
    await open();
    await screen.findByLabelText('E-mail');
    await press('Mot de passe oublié ?');
    await type2('Code reçu', 'WRONG');
    await type('E-mail', 'a@example.com');
    await type('Nouveau mot de passe', 'short');
    await press('Enregistrer');
    expect(await screen.findByText(/doit avoir 10 à 200/)).toBeTruthy();
    await type('Nouveau mot de passe', 'a new password');
    await type('Encore une fois', 'a new passwor');
    await press('Enregistrer');
    expect(await screen.findByText(/sont différents/)).toBeTruthy();
    expect(server.sent('POST /api/auth/reset')).toHaveLength(0);
    await type('Encore une fois', 'a new password');
    await press('Enregistrer');
    expect(await screen.findByText(/Ce code ne marche pas/)).toBeTruthy();
    await type('Code reçu', 'ABCD-EFGH-JKMN');
    await press('Enregistrer');
    expect(await screen.findByText('Foudre')).toBeTruthy();
    expect(server.sent('POST /api/auth/reset')[1].body).toEqual({ email: 'a@example.com', code: 'ABCD-EFGH-JKMN', new_password: 'a new password' });
    expect(await SecureStore.getItemAsync('session')).toContain('token-2');
  });

  test('changed from the settings, with the current one', async () => {
    const server = fakeServer([item({})]);
    server.routes['POST /api/auth/password'] = (c) =>
      c.body.current_password === 'right password' ? { status: 204 } : failure(401, 'invalid_credentials');
    await signedIn();
    await open();
    await screen.findByText('Foudre');
    await fireEvent.press(screen.getByRole('link', { name: 'Paramètres' }));
    await fireEvent.press(await screen.findByRole('button', { name: 'Changer de mot de passe' }));
    await type2('Mot de passe actuel', 'wrong password');
    await type('Nouveau mot de passe', 'a new password');
    await type('Encore une fois', 'a new password');
    await press('Enregistrer');
    expect(await screen.findByText('Le mot de passe actuel est incorrect.')).toBeTruthy();
    await type('Mot de passe actuel', 'right password');
    await press('Enregistrer');
    expect(await screen.findByText(/Mot de passe changé/)).toBeTruthy();
    expect(server.sent('POST /api/auth/password')[1].body.email).toBe('a@example.com');
    // Still logged in.
    expect(await SecureStore.getItemAsync('session')).toContain('token-1');
  });
});

describe('server address', () => {
  test('asked first, checked, then kept', async () => {
    await SecureStore.deleteItemAsync('server');
    const server = fakeServer();
    await open();
    await screen.findByLabelText('Adresse du serveur');
    server.routes['GET /healthz'] = () => 'offline';
    await type('Adresse du serveur', '192.168.1.20:8080');
    await press('Se connecter à ce serveur');
    expect(await screen.findByText(/Aucune réponse à cette adresse/)).toBeTruthy();
    expect(await SecureStore.getItemAsync('server')).toBeNull();

    server.routes['GET /healthz'] = () => ({ status: 200, body: { hello: 'other site' } });
    await press('Se connecter à ce serveur');
    expect(await screen.findByText(/n'est pas un serveur MTG/)).toBeTruthy();

    server.routes['GET /healthz'] = () => ({ status: 200, body: { ok: true } });
    await press('Se connecter à ce serveur');
    expect(await screen.findByLabelText('E-mail')).toBeTruthy();
    expect(await SecureStore.getItemAsync('server')).toBe('http://192.168.1.20:8080');
    await type('E-mail', 'a@example.com');
    await type('Mot de passe', 'right password');
    await press('Se connecter');
    await screen.findByText(/Ta collection est vide/);
    expect(server.sent('POST /api/auth/login')[0].host).toBe('192.168.1.20:8080');
  });

  test('changed in the settings, it ends the session of the old server', async () => {
    const server = fakeServer([item({})]);
    await signedIn();
    await open();
    await screen.findByText('Foudre');
    await fireEvent.press(screen.getByRole('link', { name: 'Paramètres' }));
    await screen.findByLabelText('Adresse du serveur');
    expect(screen.getByLabelText('Adresse du serveur').props.value).toBe('http://api.test');
    await type('Adresse du serveur', 'https://other.test');
    await press('Changer de serveur');
    expect(await screen.findByLabelText('E-mail')).toBeTruthy();
    expect(await SecureStore.getItemAsync('server')).toBe('https://other.test');
    expect(await SecureStore.getItemAsync('session')).toBeNull();
    expect(await readCopy()).toBeNull();
    // The token of a server is never sent to another.
    expect(server.calls.filter((c) => c.host === 'other.test' && c.token)).toEqual([]);
  });
});

describe('language', () => {
  test('that of the device, English when it is not translated', async () => {
    Object.assign(device, { languageCode: 'de' });
    const server = fakeServer([item({})]);
    server.routes['POST /api/cards/resolve'] = () => failure(404, 'card_not_found');
    await signedIn();
    await open('/add');
    await type2('Set', 'mh3');
    await type('Number', '1');
    await press('Find the card');
    expect(await screen.findByText(/No card with this set and number/)).toBeTruthy();
    // Cards are looked for in the language of the device all the same.
    expect(server.sent('POST /api/cards/resolve')[0].body.lang).toBe('de');
  });

  test('chosen in the settings, and kept', async () => {
    fakeServer([item({})]);
    await signedIn();
    await open('/settings');
    await fireEvent.press(await screen.findByRole('button', { name: 'English' }));
    expect(await screen.findByRole('button', { name: 'Log out' })).toBeTruthy();
    expect(await SecureStore.getItemAsync('language')).toBe('en');
    await act(() => router.back());
    // The card stays in its own language.
    expect(await screen.findByText('Foudre')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Add a card' })).toBeTruthy();
  });
});

describe('collection', () => {
  test('shows cards and value, and filters', async () => {
    fakeServer([item({}), item({ id: 'line-2', card: card({ name: 'Forest', printed_name: 'Forêt' }) })]);
    await signedIn();
    await open();
    await screen.findByText('Foudre');
    expect(screen.getByText(/4,94/)).toBeTruthy();
    expect(screen.getByText(/2 au prix estimé/)).toBeTruthy();
    await type('Filtrer', 'foret');
    expect(screen.queryByText('Foudre')).toBeNull();
    expect(screen.getByText('Forêt')).toBeTruthy();
  });

  test('loads every page', async () => {
    const server = fakeServer();
    server.routes['GET /api/collection'] = (c) =>
      c.query.get('cursor') === 'next'
        ? { status: 200, body: { items: [item({}), item({ id: 'line-2', card: card({ printed_name: 'Forêt' }) })], next_cursor: null } }
        : { status: 200, body: { items: [item({})], next_cursor: 'next' } };
    await signedIn();
    await open();
    await screen.findByText('Forêt');
    // The line that moved between two pages appears once.
    expect(screen.getAllByText('Foudre')).toHaveLength(1);
  });

  test('empty', async () => {
    fakeServer();
    await signedIn();
    await open();
    expect(await screen.findByText(/Ta collection est vide/)).toBeTruthy();
  });

  test('offline, the last copy stays readable', async () => {
    const server = fakeServer([item({})]);
    await signedIn();
    const first = await open();
    await screen.findByText('Foudre');
    await waitFor(async () => expect(await readCopy()).toContain('Foudre'), { timeout: 4000 });
    await first.unmount();
    queryClient.clear();
    server.routes['GET /api/collection'] = () => 'offline';
    server.routes['GET /api/collection/value'] = () => 'offline';
    await open();
    expect(await screen.findByText('Foudre')).toBeTruthy();
    await act(() => queryClient.invalidateQueries());
    expect(await screen.findByText(/Serveur injoignable.*copie du/)).toBeTruthy();
    expect(screen.getByText('Foudre')).toBeTruthy();
  });
});

describe('adding', () => {
  const resolved = (lang_fallback = false, change = {}) => () => ({ status: 200, body: { card: card(change), lang_fallback } });
  const find = async () => {
    await screen.findByLabelText('Édition');
    await type('Édition', ' 2X2 ');
    await type('Numéro', '0117/331');
    await press('Trouver la carte');
  };

  test('from the set and number to the collection', async () => {
    const server = fakeServer();
    server.routes['POST /api/cards/resolve'] = resolved();
    server.routes['POST /api/collection'] = () => ({ status: 200, body: item({ quantity: 3 }) });
    await signedIn();
    await open('/add');
    await find();
    await screen.findByText('Foudre');
    expect(server.sent('POST /api/cards/resolve')[0].body).toEqual({ set: '2x2', collector_number: '0117', lang: 'fr' });
    expect(server.sent('POST /api/collection')).toHaveLength(0);
    await type('Quantité', '3');
    await press('Foil');
    await press(/^LP/);
    await press('Ajouter à ma collection');
    expect(await screen.findByText(/Ajouté : 3 × Foudre/)).toBeTruthy();
    const [sent] = server.sent('POST /api/collection');
    expect(sent.body).toEqual({ scryfall_id: 'card-fr', quantity: 3, condition: 'LP', finish: 'foil', language: 'fr' });
    expect(sent.key!.length).toBeGreaterThanOrEqual(8);
  });

  test('trying again keeps the key, a change makes a new one', async () => {
    const server = fakeServer();
    server.routes['POST /api/cards/resolve'] = resolved();
    server.routes['POST /api/collection'] = () => 'offline';
    await signedIn();
    await open('/add');
    await find();
    await screen.findByText('Foudre');
    await press('Ajouter à ma collection');
    expect(await screen.findByText(/Serveur injoignable/)).toBeTruthy();
    expect(server.sent('POST /api/collection')).toHaveLength(3);
    await press('Ajouter à ma collection');
    await waitFor(() => expect(server.sent('POST /api/collection')).toHaveLength(6));
    await screen.findByText(/Serveur injoignable/);
    expect(new Set(server.sent('POST /api/collection').map((c) => c.key)).size).toBe(1);

    server.routes['POST /api/collection'] = () => ({ status: 200, body: item({ quantity: 5 }) });
    await type('Quantité', '5');
    await press('Ajouter à ma collection');
    await screen.findByText(/Ajouté : 5/);
    expect(new Set(server.sent('POST /api/collection').map((c) => c.key)).size).toBe(2);
  });

  test('unknown card, then corrected', async () => {
    const server = fakeServer();
    server.routes['POST /api/cards/resolve'] = () => failure(404, 'card_not_found');
    await signedIn();
    await open('/add');
    await find();
    expect(await screen.findByText(/Aucune carte avec cette édition et ce numéro/)).toBeTruthy();
    expect(screen.getByLabelText('Numéro').props.value).toBe('0117/331');
  });

  test('a card Scryfall does not have in French can still be a French copy', async () => {
    const server = fakeServer();
    server.routes['POST /api/cards/resolve'] = resolved(true, { lang: 'en', printed_name: undefined, scryfall_id: 'card-en' });
    server.routes['POST /api/collection'] = () => ({ status: 200, body: item({}) });
    await signedIn();
    await open('/add');
    await find();
    expect(await screen.findByText(/n'existe pas en français/i)).toBeTruthy();
    await press('Ajouter à ma collection');
    await screen.findByText(/Ajouté/);
    expect(server.sent('POST /api/collection')[0].body).toMatchObject({ scryfall_id: 'card-en', language: 'fr' });
  });

  test('refuses a bad quantity without calling the server', async () => {
    const server = fakeServer();
    server.routes['POST /api/cards/resolve'] = resolved();
    await signedIn();
    await open('/add');
    await find();
    await screen.findByText('Foudre');
    await type('Quantité', '0');
    await press('Ajouter à ma collection');
    expect(await screen.findByText(/entre 1 et 10 ?000/)).toBeTruthy();
    expect(server.sent('POST /api/collection')).toHaveLength(0);
  });

  test('by name, through the editions', async () => {
    const server = fakeServer();
    server.routes['GET /api/cards/search'] = () => ({
      status: 200,
      body: { results: [{ oracle_id: 'oracle-1', scryfall_id: 'x', name: 'Lightning Bolt', type_line: 'Instant', mana_cost: '{R}', image: '' }] },
    });
    server.routes['GET /api/cards/oracle-1/printings'] = () => ({ status: 200, body: { printings: [card({})] } });
    await signedIn();
    await open('/add');
    await screen.findByLabelText('Édition');
    await press('Par nom');
    await type('Nom de la carte', 'fou');
    await fireEvent.press(await screen.findByRole('button', { name: /Lightning Bolt/ }));
    await fireEvent.press(await screen.findByRole('button', { name: /Double Masters 2022/ }));
    expect(await screen.findByRole('button', { name: 'Ajouter à ma collection' })).toBeTruthy();
    expect(server.sent('GET /api/cards/search')[0].query.get('q')).toBe('fou');
    expect(server.sent('GET /api/cards/oracle-1/printings')[0].query.get('lang')).toBe('fr');
  });
});

describe('detail', () => {
  const start = async () => {
    const server = fakeServer([item({})]);
    server.routes['POST /api/cards/resolve'] = () => ({ status: 200, body: { card: card({ printed_type_line: 'Éphémère', printed_text: 'Inflige 3 blessures.' }), lang_fallback: false } });
    await signedIn();
    await open('/card/line-1');
    await screen.findByText('Inflige 3 blessures.');
    return server;
  };

  test('a recent local copy does not hide what the server has', async () => {
    const old = { version: 2, email: 'a@example.com', at: Date.now(), rows: [toRow(item({ quantity: 1 }))] };
    await writeCopy(JSON.stringify(old));
    await start();
    await waitFor(() => expect(screen.getByLabelText('Quantité').props.value).toBe('2'));
    expect(screen.queryByRole('button', { name: 'Enregistrer' })).toBeNull();
  });

  test('symbols are pictures, said in the text', async () => {
    await start();
    expect(screen.getByLabelText(/ rouge$/)).toBeTruthy();
    expect(screen.queryByText(/\{R\}/)).toBeNull();
  });

  test('the picture of the card is asked for under the name of the application', async () => {
    await start();
    expect(screen.getByLabelText('Foudre').props.source).toMatchObject({ headers: { 'User-Agent': 'mtg-catalog/1.0' } });
  });

  test('opened directly, it still leads back to the collection', async () => {
    await start();
    expect(router.canGoBack()).toBe(true);
    expect(screen.queryByRole('button', { name: 'Ajouter une carte' })).toBeNull();
    await act(() => router.back());
    expect(await screen.findByRole('button', { name: 'Ajouter une carte' })).toBeTruthy();
  });

  test('changes only what changed', async () => {
    const server = await start();
    server.routes['PATCH /api/collection/line-1'] = () => ({ status: 200, body: item({ quantity: 7 }) });
    await type('Quantité', '7');
    await press('Enregistrer');
    expect(await screen.findByText('Modification enregistrée.')).toBeTruthy();
    expect(server.sent('PATCH /api/collection/line-1')[0].body).toEqual({ quantity: 7 });
  });

  test('a variant that exists is explained, with a link', async () => {
    const server = await start();
    server.routes['PATCH /api/collection/line-1'] = () => failure(409, 'variant_exists', { existing_id: 'line-2' });
    await press('Foil');
    await press('Enregistrer');
    expect(await screen.findByText(/Tu as déjà une ligne/)).toBeTruthy();
    expect(screen.getByRole('button', { name: "Voir l'autre ligne" })).toBeTruthy();
  });

  test('removing asks first', async () => {
    const server = await start();
    server.routes['DELETE /api/collection/line-1'] = () => ({ status: 204 });
    await press('Supprimer');
    expect(server.sent('DELETE /api/collection/line-1')).toHaveLength(0);
    await press('Oui, supprimer');
    expect(await screen.findByText(/Ta collection est vide/)).toBeTruthy();
    expect(server.sent('DELETE /api/collection/line-1')).toHaveLength(1);
  });
});
