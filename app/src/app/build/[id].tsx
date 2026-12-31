import { router, useLocalSearchParams } from 'expo-router';
import { useMemo, useState } from 'react';
import { ActivityIndicator, FlatList, View } from 'react-native';

import { type Board, codeOf } from '@/api/client';
import { addCopies, boards, copiesOf, type DeckEditor, isBasic, neededByCard, sizeOf } from '@/lib/decks';
import { useCollection } from '@/lib/queries';
import { copiesByCard, printings } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { CardFilters, useCardFilters } from '@/ui/card-filters';
import { CardRow, RowDetails, Stepper } from '@/ui/card-row';
import { Button, Choice, Label, Notice, styles, useTheme } from '@/ui/kit';
import { DeckError, WithDeck } from '@/ui/with-deck';

/** Fills a deck from the list of the cards one has. */
export default function Build() {
  const { id } = useLocalSearchParams<{ id: string }>();
  return <WithDeck id={id}>{(editor) => <Builder editor={editor} />}</WithDeck>;
}

function Builder({ editor }: { editor: DeckEditor }) {
  const t = useTexts();
  const collection = useCollection();
  const rows = useMemo(() => collection.data && printings(collection.data), [collection.data]);
  const owned = useMemo(() => copiesByCard(collection.data ?? []), [collection.data]);
  const filters = useCardFilters(rows);
  const [board, setBoard] = useState<Board>('main');
  const [open, setOpen] = useState('');
  const { deck, content } = editor;

  const oracles = new Map(rows?.map((r) => [r.scryfallId, r.oracleId]));
  for (const e of deck.cards) if (e.card) oracles.set(e.scryfall_id, e.card.oracle_id);
  const needed = neededByCard(content, (id) => oracles.get(id));

  const header = (
    <View style={{ gap: 16, paddingBottom: 8 }}>
      {collection.isError ? <Notice danger>{t.errors[codeOf(collection.error)]}</Notice> : null}
      {rows?.length ? (
        <>
          <Choice label={t.board} value={board} options={boards.map((value) => ({ value, label: t.boards[value] }))} onChange={setBoard} />
          <CardFilters filters={filters} />
        </>
      ) : null}
    </View>
  );

  return (
    <View style={{ flex: 1 }}>
      <FlatList
        style={{ flex: 1 }}
        data={filters.shown}
        keyExtractor={(r) => r.scryfallId}
        renderItem={({ item: r }) => {
          const has = owned.get(r.oracleId) ?? 0;
          return (
            <CardRow
              image={r.image}
              name={r.name}
              mana={r.mana}
              lines={[t.printing(r.setName, r.set, r.number), t.owned(has, isBasic(r.typeLine) ? 0 : (needed.get(r.oracleId) ?? 0))]}
              right={
                <Stepper
                  name={r.name ?? ''}
                  quantity={copiesOf(content, r.scryfallId, board)}
                  onStep={(n) => editor.edit((c) => addCopies(c, r.scryfallId, board, n))}
                />
              }
              open={open === r.scryfallId}
              onToggle={() => setOpen(open === r.scryfallId ? '' : r.scryfallId)}>
              <RowDetails row={r} />
            </CardRow>
          );
        }}
        ListHeaderComponent={header}
        ListEmptyComponent={
          collection.isPending ? (
            <ActivityIndicator accessibilityLabel={t.loading} />
          ) : rows?.length ? (
            <Label tone="muted">{t.noMatch}</Label>
          ) : rows ? (
            <View style={{ gap: 16, alignItems: 'flex-start' }}>
              <Label tone="muted">{t.empty}</Label>
              <Button label={t.addCard} onPress={() => router.push('/add')} />
            </View>
          ) : (
            <Button label={t.retry} onPress={() => void collection.refetch()} busy={collection.isFetching} />
          )
        }
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={[styles.page, { gap: 8 }]}
      />
      <Summary editor={editor} />
    </View>
  );
}

/** Stays in sight while the list scrolls. */
function Summary({ editor }: { editor: DeckEditor }) {
  const t = useTexts();
  const theme = useTheme();
  const { deck, content } = editor;
  return (
    <View style={{ backgroundColor: theme.surface, borderTopWidth: 1, borderColor: theme.border }}>
      <View style={[styles.page, { paddingVertical: 10, gap: 8 }]}>
        <DeckError editor={editor} />
        <View style={{ flexDirection: 'row', gap: 12, alignItems: 'center' }}>
          <View style={styles.grow}>
            <Label tone="strong">{content.name}</Label>
            <Label tone="muted">{[t.formats[content.format], t.cardCount(sizeOf(content)), editor.saving ? t.saving : ''].filter(Boolean).join(', ')}</Label>
          </View>
          <Button label={t.seeDeck} onPress={() => router.dismissTo({ pathname: '/deck/[id]', params: { id: deck.id } })} />
        </View>
      </View>
    </View>
  );
}
