import { Platform } from 'react-native';

import type { Card } from '@/api/client';
import { cleanNumber, cleanServer, cleanSet, copyLanguages, defaultFinish, parseQuantity } from '@/lib/input';
import { picture } from '@/lib/picture';
import { splitSymbols, spoken, symbolUri } from '@/lib/symbols';
import { cardText, matches, toRow } from '@/lib/rows';
import { appLanguage, cardLanguage, texts } from '@/lib/texts';
import { card, item } from '@/testing/fixtures';

// Intl uses no-break spaces.
const plain = (s: string) => s.replace(/\s/g, ' ');

describe('texts', () => {
  const { fr, en } = texts;
  test('cents become euros, in the way of each language', () => {
    expect(plain(fr.euros(247))).toBe('2,47 €');
    expect(plain(fr.euros(12626441))).toBe('126 264,41 €');
    expect(en.euros(247)).toBe('€2.47');
  });
  test('a price says when it is estimated or missing', () => {
    expect(plain(fr.price({ finish: 'foil', eur_cents: 219, estimated: false }))).toBe('2,19 €');
    expect(plain(fr.price({ finish: 'foil', eur_cents: 219, estimated: true }))).toBe('2,19 € (estimé)');
    expect(fr.price({ finish: 'etched', eur_cents: null, estimated: false })).toBe('Prix indisponible');
    expect(en.price({ finish: 'foil', eur_cents: 219, estimated: true })).toBe('€2.19 (estimated)');
  });
  test('labels', () => {
    expect(fr.finishes.nonfoil).toBe('Normale');
    expect(fr.language('fr')).toBe('Français');
    expect(en.language('fr')).toBe('French');
    expect(fr.language('xx')).toBe('XX');
    expect(fr.date('2026-12-23T12:14:00Z')).toMatch(/23/);
  });
  test('language of the app and of the cards, from the device', () => {
    expect(appLanguage('auto', { languageCode: 'fr' })).toBe('fr');
    expect(appLanguage('auto', { languageCode: 'de' })).toBe('en');
    expect(appLanguage('auto', undefined)).toBe('en');
    expect(appLanguage('en', { languageCode: 'fr' })).toBe('en');
    expect(cardLanguage('auto', { languageCode: 'de' })).toBe('de');
    expect(cardLanguage('auto', { languageCode: 'zh', languageScriptCode: 'Hant' })).toBe('zht');
    expect(cardLanguage('auto', { languageCode: 'zh', languageScriptCode: 'Hans' })).toBe('zhs');
    expect(cardLanguage('auto', { languageCode: 'sv' })).toBe('en');
    expect(cardLanguage('fr', { languageCode: 'de' })).toBe('fr');
  });
});

describe('pictures', () => {
  afterEach(() => jest.restoreAllMocks());

  test('phones name the application to Scryfall', () => {
    expect(picture('https://x/a.jpg')).toEqual({ uri: 'https://x/a.jpg', headers: { 'User-Agent': 'mtg-catalog/1.0' } });
  });
  test('browsers keep their own name', () => {
    jest.replaceProperty(Platform, 'OS', 'web');
    expect(picture('https://x/a.jpg')).toEqual({ uri: 'https://x/a.jpg' });
  });
});

describe('symbols', () => {
  test('a text is cut around its symbols', () => {
    expect(splitSymbols('Ajoutez {G}{U/P} ici')).toEqual(['Ajoutez ', { symbol: 'G' }, { symbol: 'U/P' }, ' ici']);
    expect(splitSymbols('{3}')).toEqual([{ symbol: '3' }]);
    expect(splitSymbols('Vol')).toEqual(['Vol']);
    expect(splitSymbols('')).toEqual([]);
    expect(splitSymbols('a {b c} {')).toEqual(['a {b c} {']);
  });
  test('address of a symbol', () => {
    expect(symbolUri('G')).toBe('https://svgs.scryfall.io/card-symbols/G.svg');
    expect(symbolUri('B/G/P')).toMatch(/\/BGP\.svg$/);
    expect(symbolUri('½')).toMatch(/\/HALF\.svg$/);
    expect(symbolUri('∞')).toMatch(/\/INFINITY\.svg$/);
  });
  test('a text in words, symbols that follow each other being told apart', () => {
    const say = (text: string) => spoken(splitSymbols(text), texts.fr.symbol);
    expect(say('{2}{R}')).toBe('2, rouge');
    expect(say('{T}: Add {G}{G}.')).toBe('engager: Add vert, vert.');
  });
  test('a symbol in words', () => {
    expect(texts.fr.symbol('G')).toBe('vert');
    expect(texts.fr.symbol('T')).toBe('engager');
    expect(texts.fr.symbol('3')).toBe('3');
    expect(texts.en.symbol('G/W')).toBe('green or white');
    expect(texts.fr.symbol('U/P')).toBe('bleu ou 2 points de vie');
    expect(texts.fr.symbol('NEW')).toBe('NEW');
  });
});

describe('server address', () => {
  test.each([
    ['https://mtg.example.org', 'https://mtg.example.org'],
    [' HTTPS://MTG.example.org/ ', 'https://mtg.example.org'],
    ['http://192.168.1.20:8080/api', 'http://192.168.1.20:8080'],
    // Without a scheme: http at home, https elsewhere.
    ['192.168.1.20:8080', 'http://192.168.1.20:8080'],
    ['10.0.0.4', 'http://10.0.0.4'],
    ['172.20.0.4', 'http://172.20.0.4'],
    ['172.40.0.4', 'https://172.40.0.4'],
    ['localhost:8080', 'http://localhost:8080'],
    ['nas.local', 'http://nas.local'],
    ['mtg.example.org', 'https://mtg.example.org'],
  ])('%s', (typed, want) => expect(cleanServer(typed)).toBe(want));
  test.each(['', '   ', 'http://', 'ftp://a.org', 'two words', 'http://user:pass@host', 'a.org:port'])('refuses "%s"', (typed) =>
    expect(cleanServer(typed)).toBeNull());
});

describe('input', () => {
  test('set and number as written on the card', () => {
    expect(cleanSet(' MH3 ')).toBe('mh3');
    expect(cleanNumber(' 0123/303 ')).toBe('0123');
    expect(cleanNumber('123a')).toBe('123a');
    expect(cleanNumber('#12')).toBe('12');
  });
  test('quantity', () => {
    expect(parseQuantity('4')).toBe(4);
    expect(parseQuantity(' 10000 ')).toBe(10000);
    for (const bad of ['', '0', '-1', '1.5', '10001', 'x', '1e3']) expect(parseQuantity(bad)).toBeNull();
  });
  test('language of the copy', () => {
    const french: Card = card({ lang: 'fr' });
    expect(copyLanguages(french, 'fr')).toEqual(['fr']);
    // Not in French at Scryfall: the copy can still be French.
    expect(copyLanguages(card({ lang: 'en' }), 'fr')).toEqual(['fr', 'en']);
    // The fallback is neither the language asked for nor English.
    expect(copyLanguages(card({ lang: 'ja' }), 'fr')).toEqual(['ja']);
  });
  test('first finish of the card', () => {
    expect(defaultFinish(card({}))).toBe('nonfoil');
    expect(defaultFinish(card({ prices: [{ finish: 'foil', eur_cents: 1, estimated: false }] }))).toBe('foil');
  });
});

describe('rows', () => {
  test('a row shows the printed name and keeps the English one', () => {
    const row = toRow(item({}));
    expect(row).toMatchObject({ id: 'line-1', name: 'Foudre', englishName: 'Lightning Bolt', set: '2x2', number: '117', quantity: 2 });
    expect(row.image).toContain('/small/');
  });
  test('the image of a double-faced card is that of its front', () => {
    const images = { small: 'front-small', normal: 'front', large: 'front' };
    const front = { name: 'A', type_line: '', mana_cost: '', oracle_text: '', images };
    expect(toRow(item({ card: card({ images: null, faces: [front] }) })).image).toBe('front-small');
  });
  test('a double-faced card has the printed name of its faces', () => {
    const face = { type_line: '', mana_cost: '', oracle_text: '', images: null };
    const faces = [{ ...face, name: 'Delver of Secrets', printed_name: 'Sondeur de secrets' }, { ...face, name: 'Insectile Aberration' }];
    const row = toRow(item({ card: card({ name: 'Delver of Secrets // Insectile Aberration', printed_name: undefined, faces }) }));
    expect(row.name).toBe('Sondeur de secrets // Insectile Aberration');
    expect(row.englishName).toBe('Delver of Secrets // Insectile Aberration');
  });
  test('the text is the one written on the card, else the English one', () => {
    const french = { type_line: 'Instant', printed_type_line: 'Éphémère', mana_cost: '{R}', oracle_text: 'Deal 3.', printed_text: 'Inflige 3.' };
    expect(cardText(card(french))).toEqual([{ type: 'Éphémère', mana: '{R}', text: 'Inflige 3.' }]);
    expect(cardText(card({}))).toEqual([{ type: 'Instant', mana: '{R}', text: 'Lightning Bolt deals 3 damage to any target.' }]);
    const face = { name: 'A', type_line: 'Creature', printed_type_line: 'Créature', mana_cost: '', oracle_text: 'Flying', printed_text: 'Vol', images: null };
    expect(cardText(card({ faces: [face] }))).toEqual([{ type: 'Créature', mana: '', text: 'Vol' }]);
  });
  test('power, toughness and loyalty come with the text, and the name of each of several faces', () => {
    const front = { name: 'A', printed_name: 'Un', type_line: 'Creature', mana_cost: '{G}', oracle_text: '', power: '0', toughness: '1+*', images: null };
    const back = { name: 'B', type_line: 'Planeswalker', mana_cost: '', oracle_text: '', loyalty: '3', images: null };
    expect(cardText(card({ faces: [front, back] }))).toEqual([
      { name: 'Un', type: 'Creature', mana: '{G}', text: '', power: '0', toughness: '1+*' },
      { name: 'B', type: 'Planeswalker', mana: '', text: '', loyalty: '3' },
    ]);
  });
  test('line breaks missing at Scryfall are put back when the English text confirms them', () => {
    const text = (oracle_text: string, printed_text: string) => cardText(card({ oracle_text, printed_text }))[0].text;
    expect(text('Enchant land\nEnchanted land has "{T}: X."', 'Enchanter : terrainLe terrain enchanté a « {T} : X. »'))
      .toBe('Enchanter : terrain\nLe terrain enchanté a « {T} : X. »');
    expect(text('Enters tapped.\n{T}: Add {G}.', 'Arrive engagé.{T} : Ajoutez {G}.')).toBe('Arrive engagé.\n{T} : Ajoutez {G}.');
    // As many lines already, or a count that does not match: left as it is.
    expect(text('When McCoy enters, draw.', 'Quand McCoy arrive, piochez.')).toBe('Quand McCoy arrive, piochez.');
    expect(text('A.\nB.\nC.', 'Un.Deux.')).toBe('Un.Deux.');
  });
  test('a withdrawn card stays visible', () => {
    expect(toRow(item({ card: null }))).toMatchObject({ name: null, image: null, quantity: 2 });
  });
  test('filter in both languages, without accents or case', () => {
    const row = toRow(item({ card: card({ printed_name: 'Éclair' }) }));
    for (const q of ['', 'eclair', 'ÉCL', 'lightning', '2x2', ' bolt ']) expect(matches(row, q)).toBe(true);
    expect(matches(row, 'forest')).toBe(false);
  });
});
