import { ApiError, type Deck } from '@/api/client';
import { addCopies, type Content, contentOf, DeckEditor, moveCopies } from '@/lib/decks';

const deck = (version: number, c: Partial<Content> = {}): Deck =>
  ({
    id: 'd', name: 'Burn', format: 'modern', version, size: 0, created_at: '', updated_at: '', stats: {} as Deck['stats'], problems: [],
    ...c, cards: (c.cards ?? []).map((e) => ({ ...e, card: null })),
  });
const main = (scryfall_id: string, quantity: number) => ({ scryfall_id, quantity, board: 'main' as const });

describe('changes', () => {
  const c: Content = { name: 'a', format: 'modern', cards: [main('bolt', 3), { scryfall_id: 'bolt', quantity: 1, board: 'side' }] };
  test('copies are added, taken away, and never beyond the limits', () => {
    expect(addCopies(c, 'bolt', 'main', 1).cards[0].quantity).toBe(4);
    expect(addCopies(c, 'new', 'side', 2).cards[2]).toEqual({ scryfall_id: 'new', quantity: 2, board: 'side' });
    expect(addCopies(c, 'bolt', 'main', -3).cards).toEqual([c.cards[1]]);
    expect(addCopies(c, 'bolt', 'main', 999).cards[0].quantity).toBe(250);
    expect(addCopies(c, 'none', 'main', -1)).toEqual(c);
  });
  test('moving joins the copies already there', () => {
    expect(moveCopies(c, 'bolt', 'main', 'side').cards).toEqual([{ scryfall_id: 'bolt', quantity: 4, board: 'side' }]);
    expect(moveCopies(c, 'bolt', 'side', 'side')).toEqual(c);
  });
});

/** A save whose answers the test gives by hand. */
function saves() {
  const calls: { version: number; content: Content; ok: (d: Deck) => void; fail: (e: unknown) => void }[] = [];
  const save = (version: number, content: Content) =>
    new Promise<Deck>((ok, fail) => calls.push({ version, content, ok, fail }));
  return { calls, save };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

describe('editor', () => {
  test('changes show at once and are sent one after the other, joined', async () => {
    const { calls, save } = saves();
    const e = new DeckEditor(deck(1), save, () => {});
    e.edit((c) => addCopies(c, 'bolt', 'main', 1));
    e.edit((c) => addCopies(c, 'bolt', 'main', 1));
    e.edit((c) => addCopies(c, 'bolt', 'main', 1));
    expect(e.content.cards).toEqual([main('bolt', 3)]);
    expect(calls).toHaveLength(1);
    calls[0].ok(deck(2, { cards: [main('bolt', 1)] }));
    await settle();
    expect(e.content.cards).toEqual([main('bolt', 3)]);
    expect(calls).toHaveLength(2);
    expect(calls[1]).toMatchObject({ version: 2, content: { cards: [main('bolt', 3)] } });
    calls[1].ok(deck(3, { cards: [main('bolt', 3)] }));
    await settle();
    expect(e).toMatchObject({ saving: false, error: null, deck: { version: 3 } });
    expect(calls).toHaveLength(2);
  });

  test('without network the change is kept, and the doubtful one is sent again first', async () => {
    const { calls, save } = saves();
    const e = new DeckEditor(deck(1), save, () => {});
    e.edit((c) => addCopies(c, 'bolt', 'main', 1));
    calls[0].fail(new ApiError('unreachable'));
    await settle();
    expect(e).toMatchObject({ error: 'unreachable', saving: false });
    expect(e.content.cards).toEqual([main('bolt', 1)]);
    e.edit((c) => addCopies(c, 'bolt', 'main', 1));
    // The first one may have been written: the server only accepts the same one for this version.
    expect(calls[1]).toMatchObject({ version: 1, content: { cards: [main('bolt', 1)] } });
    calls[1].ok(deck(2, { cards: [main('bolt', 1)] }));
    await settle();
    expect(calls[2]).toMatchObject({ version: 2, content: { cards: [main('bolt', 2)] } });
  });

  test('a deck changed elsewhere gives up the change, then follows the server', async () => {
    const { calls, save } = saves();
    const e = new DeckEditor(deck(1), save, () => {});
    e.edit((c) => ({ ...c, name: 'mine' }));
    calls[0].fail(new ApiError('deck_changed'));
    await settle();
    expect(e.error).toBe('deck_changed');
    e.accept(deck(5, { name: 'theirs' }));
    expect(contentOf(e.deck).name).toBe('theirs');
    expect(e.content.name).toBe('theirs');
  });

  test('an answer of the server does not erase a change on its way, nor go back', () => {
    const { save } = saves();
    const e = new DeckEditor(deck(3, { name: 'new' }), save, () => {});
    e.accept(deck(2, { name: 'old' }));
    expect(e.content.name).toBe('new');
    e.edit((c) => ({ ...c, name: 'mine' }));
    e.accept(deck(4, { name: 'theirs' }));
    expect(e.content.name).toBe('mine');
  });
});
