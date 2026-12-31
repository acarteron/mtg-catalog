import { router, useLocalSearchParams } from 'expo-router';
import { ActivityIndicator, FlatList, Pressable, View } from 'react-native';

import { codeOf } from '@/api/client';
import { useDecks } from '@/lib/queries';
import { useTexts } from '@/lib/settings';
import { Button, Label, Notice, styles, useTheme } from '@/ui/kit';

/** The decks, to see one, or with `build` to fill it from the collection. */
export default function Decks() {
  const { build } = useLocalSearchParams<{ build?: string }>();
  const t = useTexts();
  const theme = useTheme();
  const decks = useDecks();
  return (
    <FlatList
      data={decks.data}
      keyExtractor={(d) => d.id}
      renderItem={({ item }) => (
        <Pressable
          role="link"
          onPress={() => router.push({ pathname: build ? '/build/[id]' : '/deck/[id]', params: { id: item.id } })}
          style={[styles.row, { backgroundColor: theme.surface, borderColor: theme.border }]}>
          <View style={styles.grow}>
            <Label tone="strong">{item.name}</Label>
            <Label tone="muted">{`${t.formats[item.format]}, ${t.cardCount(item.size)}`}</Label>
          </View>
        </Pressable>
      )}
      ListHeaderComponent={
        <View style={{ gap: 16, paddingBottom: 8, alignItems: 'flex-start' }}>
          {build ? <Label>{t.pickDeck}</Label> : null}
          <Button label={t.newDeck} onPress={() => router.push({ pathname: '/new-deck', params: build ? { build } : {} })} />
          {decks.isError ? <Notice danger>{t.errors[codeOf(decks.error)]}</Notice> : null}
        </View>
      }
      ListEmptyComponent={
        decks.isPending ? (
          <ActivityIndicator accessibilityLabel={t.loading} />
        ) : decks.data ? (
          <Label tone="muted">{t.noDeck}</Label>
        ) : (
          <Button label={t.retry} onPress={() => void decks.refetch()} busy={decks.isFetching} />
        )
      }
      onRefresh={() => void decks.refetch()}
      refreshing={decks.isRefetching}
      contentContainerStyle={[styles.page, { gap: 8 }]}
    />
  );
}
