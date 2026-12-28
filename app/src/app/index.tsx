import { router } from 'expo-router';
import { memo, useDeferredValue, useMemo, useState } from 'react';
import { ActivityIndicator, FlatList, Pressable, View } from 'react-native';

import { codeOf } from '@/api/client';
import { useCollection, useValue } from '@/lib/queries';
import { matches, type Row } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { Button, CardImage, Field, Label, Notice, styles, useTheme } from '@/ui/kit';

export default function Collection() {
  const t = useTexts();
  const collection = useCollection();
  const [filter, setFilter] = useState('');
  const query = useDeferredValue(filter);
  const rows = collection.data;
  const shown = useMemo(() => rows?.filter((r) => matches(r, query)), [rows, query]);

  const header = (
    <View style={{ gap: 16, paddingBottom: 8 }}>
      <View style={[styles.line, { justifyContent: 'space-between' }]}>
        <Total />
        <View style={styles.line}>
          <Button label={t.addCard} onPress={() => router.push('/add')} />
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
      {rows?.length ? <Field label={t.filter} value={filter} onChangeText={setFilter} placeholder={t.filterHint} /> : null}
    </View>
  );

  return (
    <FlatList
      data={shown}
      keyExtractor={(r) => r.id}
      renderItem={({ item }) => <Line row={item} />}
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

const Line = memo(function Line({ row }: { row: Row }) {
  const theme = useTheme();
  const t = useTexts();
  return (
    <Pressable
      role="link"
      onPress={() => router.push({ pathname: '/card/[id]', params: { id: row.id } })}
      style={[styles.row, { backgroundColor: theme.surface, borderColor: theme.border }]}>
      <CardImage uri={row.image} width={56} name="" />
      <View style={styles.grow}>
        <Label tone="strong">{row.name ?? t.withdrawn}</Label>
        <Label tone="muted">{row.set ? t.printing(row.setName, row.set, row.number) : ''}</Label>
        <Label tone="muted">{[row.condition, t.finishes[row.finish], t.language(row.language)].join(', ')}</Label>
      </View>
      <View style={{ alignItems: 'flex-end' }}>
        <Label tone="strong">{`× ${row.quantity}`}</Label>
        <Label tone="muted">{t.price(row.price)}</Label>
      </View>
    </Pressable>
  );
});
