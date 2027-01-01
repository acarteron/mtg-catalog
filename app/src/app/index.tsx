import { router } from 'expo-router';
import { memo, useCallback, useState } from 'react';
import { ActivityIndicator, FlatList, View } from 'react-native';

import { codeOf } from '@/api/client';
import { useCollection, useValue } from '@/lib/queries';
import type { Row } from '@/lib/rows';
import { useSettings, useTexts } from '@/lib/settings';
import { gap, useCardView } from '@/lib/view';
import { CardFilters, useCardFilters } from '@/ui/card-filters';
import { CardRow, RowDetails } from '@/ui/card-row';
import { CardTile } from '@/ui/card-tile';
import { Button, Label, Notice, styles } from '@/ui/kit';

export default function Collection() {
  const t = useTexts();
  const collection = useCollection();
  const rows = collection.data;
  const filters = useCardFilters(rows, ['recent', 'name', 'price', 'mana']);
  const view = useCardView();
  const [open, setOpen] = useState('');
  const toggle = useCallback((id: string) => setOpen((was) => (was === id ? '' : id)), []);

  const header = (
    <View style={{ gap: 16, paddingBottom: 8 }}>
      <View style={[styles.line, { justifyContent: 'space-between' }]}>
        <Total />
        <View style={[styles.line, { flexShrink: 1 }]}>
          <Button label={t.addCard} onPress={() => router.push('/add')} />
          <Button label={t.build} kind="plain" onPress={() => router.push({ pathname: '/decks', params: { build: '1' } })} />
        </View>
      </View>
      {collection.isError ? (
        <Notice danger>
          {t.errors[codeOf(collection.error)] +
            (rows ? t.localCopy(t.date(collection.dataUpdatedAt)) : '')}
        </Notice>
      ) : null}
      {rows?.length ? <CardFilters filters={filters} view={view} /> : null}
    </View>
  );

  return (
    <FlatList
      // The number of columns of a list cannot change.
      key={view.columns}
      numColumns={view.columns}
      columnWrapperStyle={view.columns > 1 && { gap }}
      data={filters.shown}
      keyExtractor={(r) => r.id}
      renderItem={({ item }) => view.grid ? <Tile row={item} width={view.tile} /> : <Line row={item} open={open === item.id} onToggle={toggle} />}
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
      contentContainerStyle={[styles.page, { gap: view.grid ? gap : 8 }, view.grid && { maxWidth: view.maxWidth }]}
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

type CardProps = { row: Row; open: boolean; onToggle: (id: string) => void };

const see = (row: Row) => router.push({ pathname: '/card/[id]', params: { id: row.id } });

const Line = memo(function Line({ row, open, onToggle }: CardProps) {
  const { t, cardLanguage } = useSettings();
  // Most copies are alike: only what differs is worth reading.
  const copy = [row.condition === 'NM' ? '' : row.condition, row.finish === 'nonfoil' ? '' : t.finishes[row.finish], row.language === cardLanguage ? '' : t.language(row.language)];
  return (
    <CardRow
      image={row.image}
      name={row.name}
      mana={row.mana}
      lines={[row.set ? t.printing(row.setName, row.set, row.number) : '', copy.filter(Boolean).join(', ')]}
      right={
        <View style={{ alignItems: 'flex-end', minWidth: 64 }}>
          <Label tone="strong">{`× ${row.quantity}`}</Label>
          <Label tone="muted">{t.shortPrice(row.price)}</Label>
        </View>
      }
      open={open}
      onPress={() => onToggle(row.id)}>
      <RowDetails row={row} />
      <View style={{ alignItems: 'flex-start' }}>
        <Button label={t.editCard} kind="plain" onPress={() => see(row)} />
      </View>
    </CardRow>
  );
});

const Tile = memo(function Tile({ row, width }: { row: Row; width: number }) {
  const t = useTexts();
  return (
    <CardTile row={row} width={width} name={t.copies(row.name ?? t.withdrawn, row.quantity)} onPress={() => see(row)}>
      <View style={{ flexDirection: 'row', justifyContent: 'space-between' }}>
        <Label tone="strong">{`× ${row.quantity}`}</Label>
        <Label tone="muted">{t.shortPrice(row.price)}</Label>
      </View>
    </CardTile>
  );
});
