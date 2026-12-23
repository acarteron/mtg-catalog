import type { Card, Item } from '@/api/client';

const image = (size: string) => `https://cards.example/${size}/front/1.jpg`;

export function card(change: Partial<Card>): Card {
  return {
    scryfall_id: 'card-fr',
    oracle_id: 'oracle-1',
    name: 'Lightning Bolt',
    printed_name: 'Foudre',
    set: '2x2',
    set_name: 'Double Masters 2022',
    collector_number: '117',
    lang: 'fr',
    rarity: 'uncommon',
    type_line: 'Instant',
    mana_cost: '{R}',
    oracle_text: 'Lightning Bolt deals 3 damage to any target.',
    images: { small: image('small'), normal: image('normal'), large: image('large') },
    faces: [],
    prices: [
      { finish: 'nonfoil', eur_cents: 247, estimated: true },
      { finish: 'foil', eur_cents: 219, estimated: true },
    ],
    prices_updated_at: '2026-12-23T10:00:00Z',
    ...change,
  };
}

export function item(change: Partial<Item>): Item {
  return {
    id: 'line-1',
    scryfall_id: 'card-fr',
    quantity: 2,
    condition: 'NM',
    finish: 'nonfoil',
    language: 'fr',
    price: { finish: 'nonfoil', eur_cents: 247, estimated: true },
    card: card({}),
    created_at: '2026-12-23T10:00:00Z',
    updated_at: '2026-12-23T10:00:00Z',
    ...change,
  };
}
