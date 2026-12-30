import type { Card, Condition, Finish, Item, Price } from '@/api/client';

/** What the list needs from a line. The whole card would make the local copy several times larger. */
export type Row = {
  id: string;
  /** Null if Scryfall withdrew the card. */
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

export const cardImages = (c: Card) => c.images ?? c.faces[0]?.images ?? null;

export function toRow(i: Item): Row {
  const c = i.card;
  return {
    id: i.id,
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
