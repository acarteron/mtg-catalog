import type { Card, Condition, Finish, Item, Price } from '@/api/client';

/** What the list needs from a line. The whole card would make the local copy several times larger. */
export type Row = {
  id: string;
  scryfallId: string;
  /** The card whatever its edition. Empty, as what follows, if Scryfall withdrew it. */
  oracleId: string;
  typeLine: string;
  /** Cost of the front face. */
  mana: string;
  /** Null for a withdrawn card. */
  name: string | null;
  englishName: string;
  set: string;
  setName: string;
  number: string;
  cardLang: string;
  image: string | null;
  quantity: number;
  condition: Condition;
  finish: Finish;
  language: string;
  price: Price;
};

/** The name written on the card. Double-faced cards carry it on each face. */
export function cardName(c: Card): string {
  if (c.printed_name) return c.printed_name;
  if (c.faces.some((f) => f.printed_name)) return c.faces.map((f) => f.printed_name || f.name).join(' // ');
  return c.name;
}
/**
 * Scryfall lost the line breaks of some translations ("terrainLe terrain"). They are put back only
 * when this gives exactly as many lines as the English text.
 */
function withLines(printed: string, english: string): string {
  const lines = english.split('\n').length;
  if (printed.split('\n').length >= lines) return printed;
  const cut = printed.replace(/([\p{Ll}.)»])(?=\p{Lu}|\{)/gu, '$1\n');
  return cut.split('\n').length === lines ? cut : printed;
}

export type FaceText = { name?: string; type: string; mana: string; text: string; power?: string; toughness?: string; loyalty?: string };

/** What is written on each face, in the language of the card when Scryfall has it. The name: only to tell several faces apart. */
export const cardText = (c: Card): FaceText[] =>
  (c.faces.length ? c.faces : [c]).map((f) => ({
    name: c.faces.length > 1 ? f.printed_name || f.name : undefined,
    type: f.printed_type_line || f.type_line,
    mana: f.mana_cost,
    text: f.printed_text ? withLines(f.printed_text, f.oracle_text) : f.oracle_text,
    power: f.power,
    toughness: f.toughness,
    loyalty: f.loyalty,
  }));

export const manaOf = (c: Card): string => c.mana_cost || (c.faces[0]?.mana_cost ?? '');

export const cardImages = (c: Card) => c.images ?? c.faces[0]?.images ?? null;

export function toRow(i: Item): Row {
  const c = i.card;
  return {
    id: i.id,
    scryfallId: i.scryfall_id,
    oracleId: c?.oracle_id ?? '',
    typeLine: c?.type_line ?? '',
    mana: c ? manaOf(c) : '',
    name: c && cardName(c),
    englishName: c?.name ?? '',
    set: c?.set ?? '',
    setName: c?.set_name ?? '',
    number: c?.collector_number ?? '',
    cardLang: c?.lang ?? '',
    image: c ? (cardImages(c)?.small ?? null) : null,
    quantity: i.quantity,
    condition: i.condition,
    finish: i.finish,
    language: i.language,
    price: i.price,
  };
}

const fold = (s: string): string => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

export function matches(row: Row, query: string): boolean {
  const q = fold(query.trim());
  return fold(`${row.name ?? ''}\n${row.englishName}\n${row.setName}\n${row.set}`).includes(q);
}

export const colors = ['W', 'U', 'B', 'R', 'G', 'C'] as const;
export type Color = (typeof colors)[number];

/** By what is paid for the card. C: no color at all, as lands. */
export const hasColor = (mana: string, color: Color): boolean => (color === 'C' ? !/[WUBRG]/.test(mana) : mana.includes(color));

/** What a cost is worth: X is 0, a symbol of a choice is its dearest half. */
export const manaValue = (mana: string): number =>
  [...mana.matchAll(/\{([^}]*)\}/g)].reduce((sum, [, symbol]) => {
    const n = parseInt(symbol, 10);
    return sum + (symbol === 'X' ? 0 : Number.isNaN(n) ? 1 : n);
  }, 0);

/** `recent` is the order of the server: the last changed first. */
export type Sort = 'recent' | 'name' | 'price' | 'mana';

export function sortRows(rows: Row[], by: Sort): Row[] {
  if (by === 'recent') return rows;
  const byName = (a: Row, b: Row) => a.name!.localeCompare(b.name!);
  const order = {
    name: byName,
    price: (a: Row, b: Row) => (b.price.eur_cents ?? -1) - (a.price.eur_cents ?? -1) || byName(a, b),
    mana: (a: Row, b: Row) => manaValue(a.mana) - manaValue(b.mana) || byName(a, b),
  }[by];
  // Withdrawn cards have no name, nor anything else to sort by.
  return [...rows.filter((r) => r.name !== null).sort(order), ...rows.filter((r) => r.name === null)];
}

/** Larger than the small one, for a picture that must be read. Scryfall names both the same way. */
export const largerImage = (small: string | null): string | null => small && small.replace('/small/', '/normal/');

/** What a deck can be made with: one row for each printing, whatever the condition or the finish. */
export function printings(rows: Row[]): Row[] {
  const all = new Map<string, Row>();
  for (const r of rows) {
    if (r.name === null) continue;
    const same = all.get(r.scryfallId);
    all.set(r.scryfallId, same ? { ...same, quantity: same.quantity + r.quantity } : r);
  }
  return [...all.values()].sort((a, b) => a.name!.localeCompare(b.name!));
}

/** Copies of each card, by oracle id: any edition does for a deck. */
export function copiesByCard(rows: Row[]): Map<string, number> {
  const all = new Map<string, number>();
  for (const r of rows) all.set(r.oracleId, (all.get(r.oracleId) ?? 0) + r.quantity);
  return all;
}
