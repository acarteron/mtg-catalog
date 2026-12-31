import { useDeferredValue, useMemo, useState } from 'react';
import { View } from 'react-native';

import { typeOf, typeOrder } from '@/lib/decks';
import { type Color, colors, hasColor, matches, type Row } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { Button, Choice, Field } from './kit';

/** What is looked for in a list of cards, and what is left of the list. */
export function useCardFilters(rows: Row[] | undefined) {
  const [text, setText] = useState('');
  const [more, setMore] = useState(false);
  const [type, setType] = useState('');
  const [color, setColor] = useState<Color | ''>('');
  const query = useDeferredValue(text);
  const shown = useMemo(
    () => rows?.filter((r) => matches(r, query) && (!type || typeOf(r.typeLine) === type) && (!color || hasColor(r.mana, color))),
    [rows, query, type, color],
  );
  const toggle = () => {
    setMore(!more);
    // Closed, nothing would say why cards are missing.
    setType('');
    setColor('');
  };
  return { shown, text, setText, more, toggle, type, setType, color, setColor };
}

export function CardFilters({ filters: f }: { filters: ReturnType<typeof useCardFilters> }) {
  const t = useTexts();
  return (
    <View style={{ gap: 12 }}>
      <Field label={t.filter} value={f.text} onChangeText={f.setText} placeholder={t.filterHint} />
      {f.more ? (
        <>
          <Choice label={t.cardType} value={f.type} options={[{ value: '', label: t.allTypes }, ...typeOrder.map((value) => ({ value, label: t.types[value] }))]} onChange={f.setType} />
          <Choice<Color | ''> label={t.color} value={f.color} options={[{ value: '', label: t.allColors }, ...colors.map((value) => ({ value, label: t.colors[value] }))]} onChange={f.setColor} />
        </>
      ) : null}
      <View style={{ alignItems: 'flex-start' }}>
        <Button label={f.more ? t.clearFilters : t.filters} kind="plain" onPress={f.toggle} />
      </View>
    </View>
  );
}
