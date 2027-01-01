import { fireEvent, screen, waitFor } from '@testing-library/react-native';
import * as SecureStore from 'expo-secure-store';

import type { Deck, Item } from '@/api/client';
import { boardsFor } from '@/lib/decks';
import { deleteCopy } from '@/lib/offline';
import { queryClient } from '@/lib/queries';
import { manaValue, sortRows, toRow } from '@/lib/rows';
import { card, item } from '@/testing/fixtures';
import { open } from '@/testing/open';
import { fakeServer } from '@/testing/server';

const elf = card({ scryfall_id: 'elf', oracle_id: 'e', name: 'Llanowar Elves', printed_name: 'Elfes de Llanowar', type_line: 'Creature Elf Druid', mana_cost: '{G}{G}' });
const mine = [item({}), item({ id: 'line-2', scryfall_id: 'elf', card: elf, condition: 'LP', finish: 'foil', language: 'en', price: { finish: 'foil', eur_cents: 900, estimated: false } })];
const stats = { curve: [0, 4, 0, 0, 0, 0, 0, 0], types: {}, colors: {}, total_eur_cents: 0, estimated_copies: 0, unpriced_copies: 0 };
const deck = (change: Partial<Deck> = {}): Deck => ({
  id: 'd1', name: 'Burn', format: 'modern', version: 1, size: 4, created_at: '2026-12-23T10:00:00Z', updated_at: '2026-12-23T10:00:00Z',
  cards: [{ scryfall_id: 'card-fr', quantity: 4, board: 'main', card: card({}) }], stats, problems: [], ...change,
});

const press = (name: string | RegExp) => fireEvent.press(screen.getByRole('button', { name }));
const go = async (name: string) => fireEvent.press(await screen.findByRole('link', { name }));
const names = () => screen.getAllByText(/^(Foudre|Elfes de Llanowar)$/).map((e) => e.props.children);

beforeEach(async () => {
  await SecureStore.setItemAsync('server', 'http://api.test');
  await SecureStore.setItemAsync('session', JSON.stringify({ token: 'token-1', email: 'a@example.com' }));
  await SecureStore.deleteItemAsync('view');
  queryClient.clear();
  await deleteCopy();
});
afterAll(() => queryClient.clear());

function start(items: Item[] = mine, first = deck()) {
  const server = fakeServer(items);
  server.routes['GET /api/decks'] = () => ({ status: 200, body: { decks: [first] } });
  server.routes['GET /api/decks/d1'] = () => ({ status: 200, body: first });
  return server;
}

test('the menu leads from any part to any other', async () => {
  start();
  await open();
  await screen.findByText('Foudre');
  await go('Decks');
  expect(await screen.findByRole('button', { name: 'Nouveau deck' })).toBeTruthy();
  await go('Paramètres');
  expect(await screen.findByLabelText('Adresse du serveur')).toBeTruthy();
  await go('Decks');
  expect(await screen.findByRole('button', { name: 'Nouveau deck' })).toBeTruthy();
  await go('Collection');
  expect(await screen.findByText('Foudre')).toBeTruthy();
});

test('no menu before the login', async () => {
  start();
  await SecureStore.deleteItemAsync('session');
  await open('/login');
  await screen.findByLabelText('E-mail');
  expect(screen.queryByRole('link', { name: 'Collection' })).toBeNull();
});

test('the collection is sorted, and the filters stay once folded', async () => {
  start();
  await open();
  await screen.findByText('Foudre');
  expect(names()).toEqual(['Foudre', 'Elfes de Llanowar']);
  await press('Trier et filtrer');
  // Only the types one has.
  expect(screen.queryByRole('button', { name: 'Planeswalkers' })).toBeNull();
  await press('Nom');
  expect(names()).toEqual(['Elfes de Llanowar', 'Foudre']);
  await press('Éphémères');
  expect(names()).toEqual(['Foudre']);
  await press('Trier et filtrer (1)');
  expect(screen.queryByRole('button', { name: 'Éphémères' })).toBeNull();
  expect(names()).toEqual(['Foudre']);
  await press('Effacer les filtres');
  expect(names()).toEqual(['Elfes de Llanowar', 'Foudre']);
});

test('sorting: dearest first, unknown prices and withdrawn cards last', () => {
  const price = (eur_cents: number | null) => ({ finish: 'nonfoil' as const, eur_cents, estimated: false });
  const rows = [
    toRow(item({ id: 'none', price: price(null) })), toRow(item({ id: 'gone', card: null, price: price(null) })),
    toRow(item({ id: 'cheap', price: price(1), card: card({ printed_name: 'Éclair', mana_cost: '{2}{W}' }) })), toRow(item({ id: 'dear', price: price(99), card: card({ printed_name: 'Zèbre', mana_cost: '{X}' }) })),
  ];
  const ids = (by: Parameters<typeof sortRows>[1]) => sortRows(rows, by).map((r) => r.id);
  expect(ids('price')).toEqual(['dear', 'cheap', 'none', 'gone']);
  expect(ids('name')).toEqual(['cheap', 'none', 'dear', 'gone']);
  expect(ids('mana')).toEqual(['dear', 'none', 'cheap', 'gone']);
  expect(ids('recent')).toEqual(['none', 'gone', 'cheap', 'dear']);
  expect(['', '{X}{R}', '{2}{W}{W}', '{2/W}{G/U}', '{10}'].map(manaValue)).toEqual([0, 1, 4, 3, 10]);
});

test('a row says only what is out of the ordinary', async () => {
  start();
  await open();
  await screen.findByText('Foudre');
  expect(screen.getByText('LP, Foil, Anglais')).toBeTruthy();
  expect(screen.queryByText(/Normale|NM/)).toBeNull();
  expect(screen.getByText(/^≈ 2,47/)).toBeTruthy();
  expect(screen.getByText(/^9,00/)).toBeTruthy();
});

test('pictures instead of rows, and it is remembered', async () => {
  const server = start();
  server.routes['POST /api/cards/resolve'] = () => ({ status: 200, body: { card: elf, lang_fallback: false } });
  const first = await open();
  await screen.findByText('Foudre');
  await press('Voir en images');
  await first.unmount();
  await open();
  await screen.findByRole('button', { name: 'Voir en liste' });
  await go('Elfes de Llanowar, 2 exemplaires');
  expect(await screen.findByLabelText('Quantité')).toBeTruthy();
});

test('pictures while building a deck', async () => {
  start(mine, deck({ cards: [] }));
  await open('/build/d1');
  await screen.findByText('Foudre');
  await press('Voir en images');
  expect(await screen.findByRole('button', { name: 'Un exemplaire de plus : Foudre' })).toBeTruthy();
});

test('a problem shows on its card, the others at the top; what is rarely used is put away', async () => {
  start(mine, deck({ problems: [{ code: 'too_few_cards', count: 4, limit: 60 }, { code: 'banned', scryfall_id: 'card-fr' }] }));
  await open('/deck/d1');
  expect(await screen.findByText('Foudre est interdite dans ce format.')).toBeTruthy();
  const notice = screen.getByText(/4 cartes, il en faut 60/);
  expect(notice).toHaveTextContent(/1 carte à corriger/);
  expect(notice).not.toHaveTextContent(/interdite/);
  expect(screen.queryByRole('button', { name: 'Supprimer le deck' })).toBeNull();
  await press('Plus');
  expect(screen.getByRole('button', { name: 'Supprimer le deck' })).toBeTruthy();
});

test('a commander is offered only where there is one', () => {
  expect(boardsFor('modern', [])).toEqual(['main', 'side', 'maybe']);
  expect(boardsFor('commander', [])).toContain('commander');
  // Never out of reach.
  expect(boardsFor('modern', [{ scryfall_id: 'a', quantity: 1, board: 'commander' }])).toContain('commander');
});

test('only the usual languages show at first', async () => {
  start();
  await open('/add');
  await screen.findByRole('button', { name: 'Français' });
  expect(screen.queryByRole('button', { name: 'Coréen' })).toBeNull();
  await press('Autres langues');
  await press('Coréen');
  // The chosen one stays in sight.
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Russe' })).toBeNull());
  expect(screen.getByRole('button', { name: 'Coréen' })).toBeTruthy();
});

test('results by name are in the language of the app', async () => {
  const server = start();
  server.routes['GET /api/cards/search'] = () => ({
    status: 200, body: { results: [{ oracle_id: 'e', scryfall_id: 'elf', name: 'Elfes de Llanowar', type_line: 'Creature Elf Druid', mana_cost: '{G}', image: '' }] },
  });
  await open('/add');
  await fireEvent.press(await screen.findByRole('button', { name: 'Par nom' }));
  await fireEvent.changeText(screen.getByLabelText('Nom de la carte'), 'elf');
  expect(await screen.findByText('Créature')).toBeTruthy();
  expect(screen.queryByText(/Creature Elf/)).toBeNull();
});
