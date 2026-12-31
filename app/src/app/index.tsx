import { router } from 'expo-router';
import { memo, useCallback, useState } from 'react';
import { ActivityIndicator, FlatList, View } from 'react-native';

import { codeOf } from '@/api/client';
import { useCollection, useValue } from '@/lib/queries';
import type { Row } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { CardFilters, useCardFilters } from '@/ui/card-filters';
import { CardRow, RowDetails } from '@/ui/card-row';
import { Button, Label, Notice, styles } from '@/ui/kit';

export default function Collection() {
  const t = useTexts();
  const collection = useCollection();
  const rows = collection.data;
  const filters = useCardFilters(rows);
  const [open, setOpen] = useState('');
  const toggle = useCallback((id: string) => setOpen((was) => (was === id ? '' : id)), []);

  const header = (
    <View style={{ gap: 16, paddingBottom: 8 }}>
      <View style={[styles.line, { justifyContent: 'space-between' }]}>
        <Total />
        <View style={styles.line}>
          <Button label={t.addCard} onPress={() => router.push('/add')} />
          <Button label={t.build} kind="plain" onPress={() => router.push({ pathname: '/decks', params: { build: '1' } })} />
          <Button label={t.decks} kind="plain" onPress={() => router.push('/decks')} />
          <Button label={t.settings} kind="plain" onPress={() => router.push('/settings')} />
        </View>
      </View>
      {collection.isError ? (
        <Notice danger>
          {t.errors[codeOf(collection.error)] +
            (rows ? t.localCopy(t.date(collection.dataUpdatedAt)) : '')}
        </Notice>
      ) : null}
      {rows?.length ? <CardFilters filters={filters} /> : null}
    </View>
  );

  return (
    <FlatList
      data={filters.shown}
      keyExtractor={(r) => r.id}
      renderItem={({ item }) => <Line row={item} open={open === item.id} onToggle={toggle} />}
      ListHeaderComponent={header}
      ListEmptyComponent={
        collection.isPending ? (
          <ActivityIndicator accessibilityLabel={t.loading} />
        ) : rows ? (
          <Label tone="muted">
            {rows.length ? t.noMatch : t.empty}
          </Label>
        ) : (
          <Button label={t.retry} onPress={() => void collection.refetch()} busy={collection.isFetching} />
        )
      }
      onRefresh={() => void collection.refetch()}
      refreshing={collection.isRefetching}
      keyboardShouldPersistTaps="handled"
      contentContainerStyle={[styles.page, { gap: 8 }]}
    />
  );
}

function Total() {
  const t = useTexts();
  const { data } = useValue();
  if (!data) return <View />;
  return (
    <View>
      <Label tone="title">{t.euros(data.total_eur_cents)}</Label>
      <Label tone="muted">{t.counts(data.copies, data.estimated_copies, data.unpriced_copies)}</Label>
    </View>
  );
}

const Line = memo(function Line({ row, open, onToggle }: { row: Row; open: boolean; onToggle: (id: string) => void }) {
  const t = useTexts();
  return (
    <CardRow
      image={row.image}
      name={row.name}
      mana={row.mana}
      lines={[row.set ? t.printing(row.setName, row.set, row.number) : '', [row.condition, t.finishes[row.finish], t.language(row.language)].join(', ')]}
      right={
        <View style={{ alignItems: 'flex-end' }}>
          <Label tone="strong">{`× ${row.quantity}`}</Label>
          <Label tone="muted">{t.price(row.price)}</Label>
        </View>
      }
      open={open}
      onToggle={() => onToggle(row.id)}>
      <RowDetails row={row} />
      <View style={{ alignItems: 'flex-start' }}>
        <Button label={t.editCard} kind="plain" onPress={() => router.push({ pathname: '/card/[id]', params: { id: row.id } })} />
      </View>
    </CardRow>
  );
});
