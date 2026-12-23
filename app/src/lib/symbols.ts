export type Part = string | { symbol: string };

/** Cuts a card text around its symbols: "{T}: Add {G}". */
export function splitSymbols(text: string): Part[] {
  // With a capture, one part in two is a symbol.
  return text
    .split(/\{([^{}\s]+)\}/)
    .map((part, i) => (i % 2 ? { symbol: part } : part))
    .filter((part) => part !== '');
}

const files: Record<string, string> = { '½': 'HALF', '∞': 'INFINITY' };

export const symbolUri = (symbol: string): string =>
  `https://svgs.scryfall.io/card-symbols/${files[symbol] ?? encodeURIComponent(symbol.replaceAll('/', ''))}.svg`;
