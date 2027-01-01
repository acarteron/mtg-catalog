import { type Board, type Card, codeOf, type Deck, type DeckContent, type ErrorCode, type Format } from '@/api/client';
import { cardImages, cardName, manaOf } from './rows';

export type Content = DeckContent;
export const boards: Board[] = ['commander', 'main', 'side', 'maybe'];
const mostCopies = 250;

/** The places offered for a card, the usual one first. */
export const boardsFor = (format: Format, cards: Content['cards']): Board[] =>
  format === 'commander' || format === 'duel' || cards.some((e) => e.board === 'commander') ? ['main', 'commander', 'side', 'maybe'] : ['main', 'side', 'maybe'];

export const contentOf = (d: Deck): Content => ({
  name: d.name,
  format: d.format,
  cards: d.cards.map(({ scryfall_id, quantity, board }) => ({ scryfall_id, quantity, board })),
});

/** Adds n copies, or takes them away when n is negative. */
export function addCopies(c: Content, id: string, board: Board, n: number): Content {
  const i = c.cards.findIndex((e) => e.scryfall_id === id && e.board === board);
  if (i < 0) return n > 0 ? { ...c, cards: [...c.cards, { scryfall_id: id, quantity: Math.min(n, mostCopies), board }] } : c;
  const quantity = Math.min(c.cards[i].quantity + n, mostCopies);
  return { ...c, cards: quantity > 0 ? c.cards.map((e, j) => (j === i ? { ...e, quantity } : e)) : c.cards.filter((_, j) => j !== i) };
}

export function moveCopies(c: Content, id: string, from: Board, to: Board): Content {
  const moved = c.cards.find((e) => e.scryfall_id === id && e.board === from);
  if (!moved || from === to) return c;
  return addCopies(addCopies(c, id, from, -moved.quantity), id, to, moved.quantity);
}

export const copiesOf = (c: Content, id: string, board: Board): number =>
  c.cards.find((e) => e.scryfall_id === id && e.board === board)?.quantity ?? 0;

/** Cards to play with: neither the sideboard nor the ideas. */
export const sizeOf = (c: Content): number =>
  c.cards.reduce((n, e) => n + (e.board === 'main' || e.board === 'commander' ? e.quantity : 0), 0);

/** Copies the deck needs of each card, by oracle id. Ideas are not counted. */
export function neededByCard(c: Content, oracleOf: (id: string) => string | undefined): Map<string, number> {
  const all = new Map<string, number>();
  for (const e of c.cards) {
    const oracle = oracleOf(e.scryfall_id);
    if (oracle && e.board !== 'maybe') all.set(oracle, (all.get(oracle) ?? 0) + e.quantity);
  }
  return all;
}

/** Few people count their basic lands: a deck never misses any. */
export const isBasic = (typeLine: string): boolean => typeLine.startsWith('Basic ');

/**
 * Shows the changes to a deck at once, and saves them one after the other. The server refuses a
 * change made on an old version: see `error`.
 */
export class DeckEditor {
  saving = false;
  error: ErrorCode | null = null;
  /** What the user wants, until the server has it. */
  private wanted: Content | null = null;
  /** Sent without an answer: the server may have it or not. */
  private unsure: Content | null = null;

  constructor(
    public deck: Deck,
    private readonly save: (version: number, content: Content) => Promise<Deck>,
    private readonly changed: () => void,
  ) {}

  get content(): Content {
    return this.wanted ?? contentOf(this.deck);
  }

  edit(change: (c: Content) => Content) {
    this.wanted = change(this.content);
    void this.flush();
  }

  /** Takes a deck just read from the server, unless a change is waiting. */
  accept(deck: Deck) {
    if (this.wanted || deck.version < this.deck.version) return;
    this.deck = deck;
    this.changed();
  }

  /** Sends what waits. To be called again after an error. */
  async flush() {
    if (this.saving) return this.changed();
    this.saving = true;
    this.error = null;
    this.changed();
    while (this.wanted) {
      const sent: Content = this.unsure ?? this.wanted;
      this.unsure = sent;
      try {
        this.deck = await this.save(this.deck.version, sent);
        this.unsure = null;
        if (this.wanted === sent) this.wanted = null;
      } catch (e) {
        this.error = codeOf(e);
        if (this.error !== 'unreachable') this.unsure = null;
        if (this.error === 'deck_changed' || this.error === 'deck_not_found') this.wanted = null;
        break;
      }
      this.changed();
    }
    this.saving = false;
    this.changed();
  }
}

/** What the list of a deck shows of a card. */
export type Face = { name: string; type: string; mana: string; image: string | null };

export const faceOf = (c: Card): Face => ({
  name: cardName(c),
  type: typeOf(c.type_line),
  mana: manaOf(c),
  image: cardImages(c)?.small ?? null,
});

export const typeOrder = ['creature', 'planeswalker', 'battle', 'instant', 'sorcery', 'artifact', 'enchantment', 'land', 'other'];

/** The type a card is filed under. As on the server, a land comes first whatever else it is. */
export function typeOf(line: string): string {
  const front = line.split(' // ')[0].toLowerCase();
  return ['land', ...typeOrder].find((type) => front.includes(type)) ?? 'other';
}
