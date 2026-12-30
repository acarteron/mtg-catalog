import { View } from 'react-native';

import type { Card } from '@/api/client';
import { cardText } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { CardText } from './card-text';
import { Label } from './kit';

/** What the card is and what it does: type, cost, text, power and toughness of each face. */
export function Faces({ card }: { card: Card }) {
  const t = useTexts();
  return cardText(card).map((f, i) => (
    <View key={i} style={{ gap: 2 }}>
      {f.name ? <Label tone="strong">{f.name}</Label> : null}
      <CardText tone="strong">{[f.type, f.mana].filter(Boolean).join('  ')}</CardText>
      {f.text ? <CardText>{f.text}</CardText> : null}
      {f.power && f.toughness ? <Label>{t.powerToughness(f.power, f.toughness)}</Label> : null}
      {f.loyalty ? <Label>{t.loyalty(f.loyalty)}</Label> : null}
    </View>
  ));
}
