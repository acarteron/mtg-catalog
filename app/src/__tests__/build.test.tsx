import { fireEvent, screen, waitFor } from '@testing-library/react-native';
import * as SecureStore from 'expo-secure-store';

import type { Deck, Item } from '@/api/client';
import { deleteCopy } from '@/lib/offline';
import { queryClient } from '@/lib/queries';
import { card, item } from '@/testing/fixtures';
import { open } from '@/testing/open';
import { failure, fakeServer } from '@/testing/server';

const bolt = card({});
const forest = card({ scryfall_id: 'forest', oracle_id: 'f', name: 'Forest', printed_name: 'Forêt', type_line: 'Basic Land Forest', mana_cost: '' });
const elf = card({ scryfall_id: 'elf', oracle_id: 'e', name: 'Llanowar Elves', printed_name: 'Elfes de Llanowar', type_line: 'Creature Elf Druid', mana_cost: '{G}', oracle_text: '{T}: Add {G}.', power: '1', toughness: '1' });
const known: Record<string, ReturnType<typeof card>> = { 'card-fr': bolt, forest, elf };
const mine = [
  item({ quantity: 2 }),
  item({ id: 'line-2', quantity: 1, condition: 'LP' }), // the same printing, in another condition
  item({ id: 'line-3', scryfall_id: 'elf', quantity: 1, card: elf }),
  item({ id: 'line-4', scryfall_id: 'forest', quantity: 1, card: forest }),
  item({ id: 'line-5', scryfall_id: 'gone', card: null }),
];

const stats = { curve: [0, 0, 0, 0, 0, 0, 0, 0], types: {}, colors: {}, total_eur_cents: 0, estimated_copies: 0, unpriced_copies: 0 };
const empty: Deck = {
  id: 'd1', name: 'Vert', format: 'casual', version: 1, size: 0, created_at: '2026-12-23T10:00:00Z', updated_at: '2026-12-23T10:00:00Z',
  cards: [], stats, problems: [],
};

const press = (name: string | RegExp) => fireEvent.press(screen.getByRole('button', { name }));
const type = (label: string, text: string) => fireEvent.changeText(screen.getByLabelText(label), text);
const more = (name: string) => press(`Un exemplaire de plus : ${name}`);

beforeEach(async () => {
  await SecureStore.setItemAsync('server', 'http://api.test');
  await SecureStore.setItemAsync('session', JSON.stringify({ token: 'token-1', email: 'a@example.com' }));
  const { queries, mutations } = queryClient.getDefaultOptions();
  queryClient.setDefaultOptions({ queries: { ...queries, retryDelay: 5 }, mutations: { ...mutations, retryDelay: 5 } });
  queryClient.clear();
  await deleteCopy();
});
afterAll(() => queryClient.clear());

function start(items: Item[] = mine, first = empty) {
  const server = fakeServer(items);
  let kept = first;
  server.routes['GET /api/decks'] = () => ({ status: 200, body: { decks: [kept] } });
  server.routes['POST /api/decks'] = ({ body }) => ({ status: 200, body: (kept = { ...empty, ...body }) });
  server.routes['GET /api/decks/d1'] = () => ({ status: 200, body: kept });
  server.routes['PUT /api/decks/d1'] = ({ body }) => {
    if (body.version !== kept.version) return failure(409, 'deck_changed');
    kept = { ...kept, ...body, version: kept.version + 1, cards: body.cards.map((e: any) => ({ ...e, card: known[e.scryfall_id] })) };
    return { status: 200, body: kept };
  };
  return Object.assign(server, { cards: () => kept.cards.map((e) => [e.scryfall_id, e.board, e.quantity]) });
}

test('from the collection to a new deck, filled with the cards one has', async () => {
  const server = start();
  await open();
  await screen.findByText('Elfes de Llanowar');
  await press('Construire un deck');
  await fireEvent.press(await screen.findByRole('button', { name: 'Nouveau deck' }));
  await screen.findByLabelText('Nom du deck');
  await type('Nom du deck', 'Vert');
  await press('Créer le deck');
  await screen.findByRole('button', { name: 'Un exemplaire de plus : Elfes de Llanowar' });
  // Two lines of the collection, one printing; a withdrawn card cannot be played.
  expect(screen.getAllByRole('button', { name: 'Un exemplaire de plus : Foudre' })).toHaveLength(1);
  expect(screen.getByText(/Tu en as 3$/)).toBeTruthy();
  expect(screen.queryByText('Carte retirée du catalogue')).toBeNull();
  await more('Foudre');
  await more('Foudre');
  await more('Elfes de Llanowar');
  await press('Un exemplaire de moins : Foudre');
  expect(await screen.findByText(/Libre, 2 cartes/)).toBeTruthy();
  await waitFor(() => expect(server.cards()).toEqual([['card-fr', 'main', 1], ['elf', 'main', 1]]));
  await press('Voir le deck');
  expect(await screen.findByText('Créatures (1)')).toBeTruthy();
  expect(screen.getByText('Éphémères (1)')).toBeTruthy();
});

test('from the collection to a deck that exists', async () => {
  const server = start();
  await open('/decks?build=1');
  await fireEvent.press(await screen.findByRole('link', { name: /^Vert/ }));
  await screen.findByRole('button', { name: 'Un exemplaire de plus : Foudre' });
  await press('Réserve');
  await more('Foudre');
  await waitFor(() => expect(server.cards()).toEqual([['card-fr', 'side', 1]]));
  // Each place has its own count.
  expect(screen.getByRole('button', { name: 'Un exemplaire de moins : Foudre' })).toBeTruthy();
  await press('Deck principal');
  expect(screen.queryByRole('button', { name: 'Un exemplaire de moins : Foudre' })).toBeNull();
});

test('more copies than one has: it is said, not refused, except for basic lands', async () => {
  const server = start();
  await open('/build/d1');
  await screen.findByRole('button', { name: 'Un exemplaire de plus : Foudre' });
  await more('Elfes de Llanowar');
  expect(screen.queryByText(/le deck en demande/)).toBeNull();
  await more('Elfes de Llanowar');
  await more('Forêt');
  await more('Forêt');
  expect(await screen.findByText(/Tu en as 1, le deck en demande 2/)).toBeTruthy();
  expect(screen.getAllByText(/le deck en demande/)).toHaveLength(1);
  await waitFor(() => expect(server.cards()).toEqual([['elf', 'main', 2], ['forest', 'main', 2]]));
});

test('the deck says which cards are missing from the collection', async () => {
  const cards: Deck['cards'] = [
    { scryfall_id: 'card-fr', quantity: 3, board: 'main', card: bolt },
    { scryfall_id: 'elf', quantity: 1, board: 'main', card: { ...elf, oracle_id: 'other' } },
  ];
  start(mine, { ...empty, cards });
  await open('/deck/d1');
  expect(await screen.findByText('Pas dans ta collection')).toBeTruthy();
  expect(screen.queryByText(/le deck en demande/)).toBeNull();
  await more('Foudre');
  expect(await screen.findByText('Tu en as 3, le deck en demande 4')).toBeTruthy();
  await press('Depuis ma collection');
  expect(await screen.findByText(/Tu en as 3, le deck en demande 4/)).toBeTruthy();
});

test('cards are filtered by name, type and color', async () => {
  start();
  await open('/build/d1');
  await screen.findByText('Foudre');
  await press('Trier et filtrer');
  await press('Créatures');
  expect(screen.queryByText('Foudre')).toBeNull();
  expect(screen.getByText('Elfes de Llanowar')).toBeTruthy();
  await press('Rouge');
  expect(screen.getByText(/Aucune carte ne correspond/)).toBeTruthy();
  await press('Effacer les filtres');
  expect(screen.getByText('Foudre')).toBeTruthy();
  await type('Filtrer', 'foret');
  expect(screen.queryByText('Foudre')).toBeNull();
  expect(screen.getByText('Forêt')).toBeTruthy();
});

test('a card of the collection unfolds, and leads to its page', async () => {
  const server = start([item({ id: 'line-3', scryfall_id: 'elf', quantity: 1, card: elf })]);
  server.routes['POST /api/cards/resolve'] = () => ({ status: 200, body: { card: elf, lang_fallback: false } });
  await open();
  await screen.findByText('Elfes de Llanowar');
  expect(server.sent('POST /api/cards/resolve')).toHaveLength(0);
  await press(/^Elfes de Llanowar/);
  expect(await screen.findByText('Force / endurance : 1/1')).toBeTruthy();
  await press('Modifier ou supprimer');
  expect(await screen.findByLabelText('Quantité')).toBeTruthy();
});

test('without a card, the way to add one', async () => {
  start([]);
  await open('/build/d1');
  expect(await screen.findByText(/Ta collection est vide/)).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Ajouter une carte' })).toBeTruthy();
});
