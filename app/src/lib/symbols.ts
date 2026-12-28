export type Part = string | { symbol: string };

/** Cuts a card text around its symbols: "{T}: Add {G}". */
export function splitSymbols(text: string): Part[] {
  // With a capture, one part in two is a symbol.
  return text
    .split(/\{([^{}\s]+)\}/)
    .map((part, i) => (i % 2 ? { symbol: part } : part))
    .filter((part) => part !== '');
}

/** The text as a screen reader says it. */
export const spoken = (parts: Part[], say: (symbol: string) => string): string =>
  parts
    .map((p, i) => (typeof p === 'string' ? p : (typeof (parts[i - 1] ?? '') === 'string' ? '' : ', ') + say(p.symbol)))
    .join('')
    .trim();

const files: Record<string, string> = { '½': 'HALF', '∞': 'INFINITY' };

export const symbolUri = (symbol: string): string =>
  `https://svgs.scryfall.io/card-symbols/${files[symbol] ?? encodeURIComponent(symbol.replaceAll('/', ''))}.svg`;
