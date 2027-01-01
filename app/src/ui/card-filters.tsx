import { useDeferredValue, useMemo, useState } from 'react';
import { View } from 'react-native';

import { typeOf, typeOrder } from '@/lib/decks';
import { type Color, colors, hasColor, matches, type Row, type Sort, sortRows } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { useCardView } from '@/lib/view';
import { Button, Choice, Field, styles } from './kit';

/** What is looked for in a list of cards, in what order, and what is left of the list. */
export function useCardFilters(rows: Row[] | undefined, sorts: Sort[]) {
  const [text, setText] = useState('');
  const [more, setMore] = useState(false);
  const [sort, setSort] = useState(sorts[0]);
  const [type, setType] = useState('');
  const [color, setColor] = useState<Color | ''>('');
  const query = useDeferredValue(text);
  const sorted = useMemo(() => rows && sortRows(rows, sort), [rows, sort]);
  const shown = useMemo(
    () => sorted?.filter((r) => matches(r, query) && (!type || typeOf(r.typeLine) === type) && (!color || hasColor(r.mana, color))),
    [sorted, query, type, color],
  );
  const types = useMemo(() => {
    const some = new Set(rows?.map((r) => typeOf(r.typeLine)));
    return typeOrder.filter((one) => some.has(one));
  }, [rows]);
  const clear = () => {
    setType('');
    setColor('');
  };
  return { shown, text, setText, more, setMore, sorts, sort, setSort, types, type, setType, color, setColor, clear };
}

type Props = { filters: ReturnType<typeof useCardFilters>; view: ReturnType<typeof useCardView> };

export function CardFilters({ filters: f, view }: Props) {
  const t = useTexts();
  const active = Number(!!f.type) + Number(!!f.color);
  return (
    <View style={{ gap: 12 }}>
      <Field label={t.filter} value={f.text} onChangeText={f.setText} placeholder={t.filterHint} />
      <View style={styles.line}>
        <Button label={t.filters(active)} expanded={f.more} kind="plain" onPress={() => f.setMore(!f.more)} />
        <Button label={view.grid ? t.asList : t.asPictures} kind="plain" onPress={view.toggle} />
        {active ? <Button label={t.clearFilters} kind="plain" onPress={f.clear} /> : null}
      </View>
      {f.more ? (
        <>
          <Choice label={t.sort} value={f.sort} options={f.sorts.map((value) => ({ value, label: t.sorts[value] }))} onChange={f.setSort} />
          <Choice label={t.cardType} value={f.type} options={[{ value: '', label: t.allTypes }, ...f.types.map((value) => ({ value, label: t.types[value] }))]} onChange={f.setType} />
          <Choice<Color | ''> label={t.color} value={f.color} options={[{ value: '', label: t.allColors }, ...colors.map((value) => ({ value, label: t.colors[value] }))]} onChange={f.setColor} />
        </>
      ) : null}
    </View>
  );
}
