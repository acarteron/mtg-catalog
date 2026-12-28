import { router, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, ScrollView, View } from 'react-native';

import { ApiError, type Change, codeOf, type Condition, type Finish } from '@/api/client';
import { parseQuantity } from '@/lib/input';
import { useCard, useCollection, useRemove, useUpdate } from '@/lib/queries';
import { cardImages, cardText, type Row } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { CardText } from '@/ui/card-text';
import { Button, CardImage, Choice, Field, Label, Notice, optionsOf, styles } from '@/ui/kit';

export default function Detail() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const t = useTexts();
  const collection = useCollection();
  const row = collection.data?.find((r) => r.id === id);
  return (
    <ScrollView keyboardShouldPersistTaps="handled">
      <View style={styles.page}>
        {row ? (
          <Line key={id} row={row} />
        ) : collection.isPending ? (
          <ActivityIndicator accessibilityLabel={t.loading} />
        ) : (
          <>
            <Notice danger>{t.errors[collection.data ? 'item_not_found' : codeOf(collection.error)]}</Notice>
            <Button label={t.back} kind="plain" onPress={() => router.dismissTo('/')} />
          </>
        )}
      </View>
    </ScrollView>
  );
}

function Line({ row }: { row: Row }) {
  const t = useTexts();
  const card = useCard(row).data?.card;
  // Only what the user touched: the rest follows the server.
  const [edit, setEdit] = useState<{ quantity?: string; condition?: Condition; finish?: Finish }>({});
  const { quantity = String(row.quantity), condition = row.condition, finish = row.finish } = edit;
  const [asking, setAsking] = useState(false);
  const [badQuantity, setBadQuantity] = useState(false);
  const update = useUpdate(row.id);
  const remove = useRemove(row.id);

  const n = parseQuantity(quantity);
  const changed = n !== row.quantity || condition !== row.condition || finish !== row.finish;
  const submit = () => {
    setBadQuantity(n === null);
    if (n === null) return;
    const change: Change = {};
    if (n !== row.quantity) change.quantity = n;
    if (condition !== row.condition) change.condition = condition;
    if (finish !== row.finish) change.finish = finish;
    update.mutate(change, { onSuccess: () => setEdit({}) });
  };

  const existing = update.error instanceof ApiError ? update.error.existingId : undefined;
  const finishes = card?.prices.map((p) => p.finish) ?? [row.finish];
  return (
    <>
      <View style={[styles.line, { alignItems: 'flex-start' }]}>
        <CardImage uri={(card && cardImages(card)?.normal) ?? row.image} width={240} name={row.name ?? t.withdrawn} />
        <View style={{ gap: 8, flexShrink: 1, flexGrow: 1, flexBasis: 280, minWidth: 240 }}>
          <Label tone="title">{row.name ?? t.withdrawn}</Label>
          {row.englishName && row.englishName !== row.name ? <Label tone="muted">{row.englishName}</Label> : null}
          {row.set ? <Label>{t.printing(row.setName, row.set, row.number)}</Label> : null}
          <Label>{t.copyIn(t.language(row.language))}</Label>
          <Label>{t.unitPrice(t.price(row.price))}</Label>
          {card ? <Label tone="muted">{t.priceDate(t.date(card.prices_updated_at))}</Label> : null}
          {(card ? cardText(card) : []).map((f, i) => (
            <View key={i} style={{ gap: 2 }}>
              <CardText tone="strong">{[f.type, f.mana].filter(Boolean).join('  ')}</CardText>
              {f.text ? <CardText>{f.text}</CardText> : null}
            </View>
          ))}
        </View>
      </View>
      <Field label={t.quantity} value={quantity} onChangeText={(s) => setEdit({ ...edit, quantity: s })} inputMode="numeric" selectTextOnFocus />
      {badQuantity ? <Notice danger>{t.badQuantity}</Notice> : null}
      <Choice label={t.condition} value={condition} options={optionsOf(t.conditions)} onChange={(c) => setEdit({ ...edit, condition: c })} />
      <Choice label={t.finish} value={finish} options={finishes.map((f) => ({ value: f, label: t.finishes[f] }))} onChange={(f) => setEdit({ ...edit, finish: f })} />
      {update.isError ? <Notice danger>{t.errors[codeOf(update.error)]}</Notice> : null}
      {existing ? (
        <Button label={t.otherLine} kind="plain" onPress={() => router.replace({ pathname: '/card/[id]', params: { id: existing } })} />
      ) : null}
      {update.isSuccess && !changed ? <Notice>{t.saved}</Notice> : null}
      {remove.isError ? <Notice danger>{t.errors[codeOf(remove.error)]}</Notice> : null}
      {asking ? <Label tone="strong">{t.confirmRemove(row.quantity)}</Label> : null}
      <View style={styles.line}>
        {asking ? (
          <>
            <Button
              label={t.yesRemove}
              kind="danger"
              busy={remove.isPending}
              onPress={() => remove.mutate(undefined, { onSuccess: () => router.dismissTo('/') })}
            />
            <Button label={t.keep} kind="plain" onPress={() => setAsking(false)} />
          </>
        ) : (
          <>
            {changed ? <Button label={t.save} onPress={submit} busy={update.isPending} /> : null}
            <Button label={t.remove} kind="danger" onPress={() => setAsking(true)} />
          </>
        )}
      </View>
    </>
  );
}
