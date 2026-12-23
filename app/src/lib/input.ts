import type { Card, Finish } from '@/api/client';

export const maxQuantity = 10000;

export const cleanSet = (s: string): string => s.trim().toLowerCase();

/** "0123/303" is printed on cards: the number is what comes before the slash. */
export const cleanNumber = (s: string): string => s.trim().replace(/^#/, '').split('/')[0].trim();

export function parseQuantity(s: string): number | null {
  const text = s.trim();
  if (!/^\d+$/.test(text)) return null;
  const n = Number(text);
  return n >= 1 && n <= maxQuantity ? n : null;
}

/**
 * Languages a copy may have, the likeliest first. An English card stands for the languages that
 * Scryfall does not have, so the copy keeps the language that was asked for.
 */
export const copyLanguages = (card: Card, asked: string): string[] =>
  card.lang === 'en' && asked !== 'en' ? [asked, 'en'] : [card.lang];

export const defaultFinish = (card: Card): Finish => card.prices[0]?.finish ?? 'nonfoil';

const atHome = /^(localhost|127\.|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.|[^.]+$|.+\.local$)/;

/** The address of a server as typed, reduced to its scheme, host and port. Null if it is not one. */
export function cleanServer(typed: string): string | null {
  const [, scheme, host, port] =
    /^(?:(https?):\/\/)?([a-z0-9][a-z0-9.-]*)(:\d{1,5})?(?:[/?#]\S*)?$/.exec(typed.trim().toLowerCase()) ?? [];
  if (!host) return null;
  return `${scheme ?? (atHome.test(host) ? 'http' : 'https')}://${host}${port ?? ''}`;
}
