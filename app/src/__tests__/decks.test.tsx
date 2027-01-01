import { act, fireEvent, screen, waitFor } from '@testing-library/react-native';
import * as SecureStore from 'expo-secure-store';

import type { Deck } from '@/api/client';
import { deleteCopy } from '@/lib/offline';
import { queryClient } from '@/lib/queries';
import { card } from '@/testing/fixtures';
import { open } from '@/testing/open';
import { failure, fakeServer } from '@/testing/server';

const stats = { curve: [0, 4, 0, 0, 0, 0, 0, 0], types: { instant: 4 }, colors: { R: 4 }, total_eur_cents: 988, estimated_copies: 4, unpriced_copies: 0 };
const forest = card({ scryfall_id: 'forest', oracle_id: 'f', name: 'Forest', printed_name: 'Forêt', type_line: 'Basic Land — Forest', mana_cost: '' });
const known: Record<string, ReturnType<typeof card>> = { 'card-fr': card({}), forest };
const deck = (change: Partial<Deck> = {}): Deck => ({
  id: 'd1', name: 'Burn', format: 'modern', version: 1, size: 4, created_at: '2026-12-23T10:00:00Z', updated_at: '2026-12-23T10:00:00Z',
  cards: [{ scryfall_id: 'card-fr', quantity: 4, board: 'main', card: card({}) }], stats,
  problems: [{ code: 'too_few_cards', count: 4, limit: 60 }], ...change,
});

const press = (name: string | RegExp) => fireEvent.press(screen.getByRole('button', { name }));
const type = (label: string, text: string) => fireEvent.changeText(screen.getByLabelText(label), text);
beforeEach(async () => {
  await SecureStore.setItemAsync('server', 'http://api.test');
  await SecureStore.setItemAsync('session', JSON.stringify({ token: 'token-1', email: 'a@example.com' }));
  const { queries, mutations } = queryClient.getDefaultOptions();
  queryClient.setDefaultOptions({ queries: { ...queries, retryDelay: 5 }, mutations: { ...mutations, retryDelay: 5 } });
  queryClient.clear();
  await deleteCopy();
});
afterAll(() => queryClient.clear());

/** A server that keeps one deck, as the real one does. */
function deckServer(first = deck()) {
  const server = fakeServer();
  let kept = first;
  server.routes['GET /api/decks/d1'] = () => ({ status: 200, body: kept });
  server.routes['PUT /api/decks/d1'] = ({ body }) => {
    if (body.version !== kept.version) return failure(409, 'deck_changed');
    kept = { ...kept, ...body, version: kept.version + 1, cards: body.cards.map((e: any) => ({ ...e, card: known[e.scryfall_id] })) };
    return { status: 200, body: kept };
  };
  return Object.assign(server, { change: (c: Partial<Deck>) => (kept = { ...kept, ...c, version: kept.version + 1 }) });
}

test('the list of decks', async () => {
  const server = fakeServer();
  server.routes['GET /api/decks'] = () => ({ status: 200, body: { decks: [deck({ size: 60 })] } });
  await open('/decks');
  expect(await screen.findByText('Burn')).toBeTruthy();
  expect(screen.getByText('Modern, 60 cartes')).toBeTruthy();
});

test('a deck is made from a list, unknown lines being said first', async () => {
  const server = deckServer();
  const cards = deck().cards;
  server.routes['POST /api/decks/import'] = () => ({ status: 200, body: { cards, unknown: ['1 Nope'] } });
  server.routes['POST /api/decks'] = () => ({ status: 200, body: deck() });
  await open('/new-deck');
  await screen.findByLabelText('Nom du deck');
  await press('Créer le deck');
  expect(await screen.findByText('Donne un nom au deck.')).toBeTruthy();
  await type('Nom du deck', ' Burn ');
  await press('Modern');
  await type('Liste de cartes (facultatif)', '4 Foudre\n1 Nope');
  await press('Créer le deck');
  expect(await screen.findByText('Ligne non reconnue : 1 Nope')).toBeTruthy();
  expect(server.sent('POST /api/decks')).toHaveLength(0);
  await press('Créer sans ces lignes');
  expect(await screen.findByText(/4 cartes, il en faut 60/)).toBeTruthy();
  const [sent] = server.sent('POST /api/decks');
  expect(sent.body).toEqual({ name: 'Burn', format: 'modern', cards: [{ scryfall_id: 'card-fr', quantity: 4, board: 'main' }] });
  expect(sent.key).toMatch(/^[0-9a-f]{32}$/);
});

test('a deck shows its cards by type, its value, its curve and its problems', async () => {
  deckServer(deck({ cards: [...deck().cards, { scryfall_id: 'forest', quantity: 2, board: 'main', card: forest }, { scryfall_id: 'gone', quantity: 1, board: 'side', card: null }] }));
  await open('/deck/d1');
  expect(await screen.findByText('Éphémères (4)')).toBeTruthy();
  expect(screen.getByText('Terrains (2)')).toBeTruthy();
  expect(screen.getByText('Réserve (1)')).toBeTruthy();
  expect(screen.getByText('Modern, 6 cartes')).toBeTruthy();
  expect(screen.getByLabelText('Coût 1 : 4 cartes')).toBeTruthy();
  expect(screen.getByLabelText('Coût 7+ : 0 carte')).toBeTruthy();
});

test('copies are added and taken away, and saved', async () => {
  const server = deckServer();
  await open('/deck/d1');
  await screen.findByText('Éphémères (4)');
  await press('Un exemplaire de moins : Foudre');
  expect(await screen.findByText('Éphémères (3)')).toBeTruthy();
  await press('Un exemplaire de moins : Foudre');
  await waitFor(() => expect(server.sent('PUT /api/decks/d1').at(-1)?.body.cards[0].quantity).toBe(2));
  await screen.findByText('Modern, 2 cartes');
});

test('a selected card shows what it is and what it does', async () => {
  const courser = card({ name: 'Centaur Courser', printed_name: 'Coursier centaure', type_line: 'Creature', printed_type_line: 'Créature : centaure', oracle_text: 'Trample', printed_text: 'Piétinement', power: '3', toughness: '3' });
  deckServer(deck({ cards: [{ scryfall_id: 'card-fr', quantity: 4, board: 'main', card: courser }] }));
  await open('/deck/d1');
  await screen.findByText('Créatures (4)');
  expect(screen.queryByText('Piétinement')).toBeNull();
  await press(/^Coursier centaure/);
  expect(await screen.findByText('Piétinement')).toBeTruthy();
  expect(screen.getByText(/^Créature : centaure/)).toBeTruthy();
  expect(screen.getByText('Force / endurance : 3/3')).toBeTruthy();
  expect(screen.getByText('Centaur Courser')).toBeTruthy();
  expect(screen.getByText('Double Masters 2022 (2X2) n° 117')).toBeTruthy();
  expect(screen.getByLabelText('Coursier centaure')).toBeTruthy(); // the large picture
  await press(/^Coursier centaure/);
  expect(screen.queryByText('Piétinement')).toBeNull();
});

test('a card moves to the sideboard', async () => {
  const server = deckServer();
  await open('/deck/d1');
  await screen.findByText('Éphémères (4)');
  await press(/^Foudre/);
  await press('Réserve');
  expect(await screen.findByText('Réserve (4)')).toBeTruthy();
  await waitFor(() => expect(server.sent('PUT /api/decks/d1')[0].body.cards).toEqual([{ scryfall_id: 'card-fr', quantity: 4, board: 'side' }]));
});

test('a card is added by its name, at once', async () => {
  const server = deckServer();
  server.routes['GET /api/cards/search'] = () => ({
    status: 200, body: { results: [{ oracle_id: 'f', scryfall_id: 'forest', name: 'Forest', type_line: 'Basic Land — Forest', mana_cost: '', image: '' }] },
  });
  await open('/deck/d1');
  await screen.findByText('Éphémères (4)');
  await press('Ajouter des cartes');
  await type('Nom de la carte', 'for');
  await fireEvent.press(await screen.findByRole('button', { name: /Forest/ }));
  expect(await screen.findByText('Terrains (1)')).toBeTruthy();
  expect(screen.getByText('Ajouté : Forest')).toBeTruthy();
  await waitFor(() => expect(server.sent('PUT /api/decks/d1')).toHaveLength(1));
  // Then in the language the server gives.
  expect(await screen.findByText('Forêt')).toBeTruthy();
});

test('a deck changed elsewhere: it is said, and the last version shows', async () => {
  const server = deckServer();
  await open('/deck/d1');
  await screen.findByText('Éphémères (4)');
  await act(() => void server.change({ name: 'Autre nom' }));
  await press('Un exemplaire de plus : Foudre');
  expect(await screen.findByText(/modifié ailleurs/)).toBeTruthy();
  expect(await screen.findByText('Éphémères (4)')).toBeTruthy();
  await press('Plus');
  await press('Nom et format');
  expect(screen.getByLabelText('Nom du deck').props.value).toBe('Autre nom');
});

test('without network the change stays on screen and can be sent again', async () => {
  const server = deckServer();
  const put = server.routes['PUT /api/decks/d1'];
  server.routes['PUT /api/decks/d1'] = () => 'offline';
  await open('/deck/d1');
  await screen.findByText('Éphémères (4)');
  await press('Un exemplaire de plus : Foudre');
  expect(await screen.findByText(/Serveur injoignable/)).toBeTruthy();
  expect(screen.getByText('Éphémères (5)')).toBeTruthy();
  server.routes['PUT /api/decks/d1'] = put;
  await press('Réessayer');
  await waitFor(() => expect(screen.queryByText(/Serveur injoignable/)).toBeNull());
  expect(screen.getByText('Éphémères (5)')).toBeTruthy();
});

test('name and format change, the list is exported, the deck is removed', async () => {
  const server = deckServer();
  server.routes['GET /api/decks'] = () => ({ status: 200, body: { decks: [] } });
  server.routes['GET /api/decks/d1/export'] = () => ({ status: 200, body: { text: 'Deck\n4 Lightning Bolt (2X2) 117\n' } });
  server.routes['DELETE /api/decks/d1'] = () => ({ status: 200, body: {} });
  await open('/deck/d1');
  await screen.findByText('Éphémères (4)');
  await press('Plus');
  await press('Nom et format');
  await type('Nom du deck', 'Rouge');
  await press('Pauper');
  await press('Enregistrer');
  await waitFor(() => expect(server.sent('PUT /api/decks/d1')[0].body).toMatchObject({ name: 'Rouge', format: 'pauper' }));
  await press('Exporter la liste');
  expect((await screen.findByLabelText('Liste à copier')).props.value).toMatch(/^Deck\n4 Lightning Bolt/);
  await press('Supprimer le deck');
  await press('Oui, supprimer');
  expect(await screen.findByText(/pas encore de deck/)).toBeTruthy();
});
