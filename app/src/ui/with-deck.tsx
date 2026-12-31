import type { ReactNode } from 'react';
import { ActivityIndicator, View } from 'react-native';

import { codeOf } from '@/api/client';
import type { DeckEditor } from '@/lib/decks';
import { useDeck } from '@/lib/queries';
import { useTexts } from '@/lib/settings';
import { Button, Notice, styles } from './kit';

/** Reads a deck to change, then shows it. */
export function WithDeck({ id, children }: { id: string; children: (editor: DeckEditor) => ReactNode }) {
  const t = useTexts();
  const { editor, query } = useDeck(id);
  if (editor) return children(editor);
  return (
    <View style={styles.page}>
      {query.isError ? (
        <>
          <Notice danger>{t.errors[codeOf(query.error)]}</Notice>
          <Button label={t.retry} onPress={() => void query.refetch()} busy={query.isFetching} />
        </>
      ) : (
        <ActivityIndicator accessibilityLabel={t.loading} />
      )}
    </View>
  );
}

/** A change that could not be saved. */
export function DeckError({ editor }: { editor: DeckEditor }) {
  const t = useTexts();
  if (!editor.error) return null;
  return (
    <>
      <Notice danger>{t.errors[editor.error]}</Notice>
      {editor.error === 'deck_changed' ? null : <Button label={t.retry} onPress={() => void editor.flush()} busy={editor.saving} />}
    </>
  );
}
