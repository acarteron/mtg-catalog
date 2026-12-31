import { useMutation } from '@tanstack/react-query';
import { router, useLocalSearchParams } from 'expo-router';
import { useRef, useState } from 'react';
import { ScrollView, View } from 'react-native';

import { api, codeOf, type DeckContent, type Format } from '@/api/client';
import { newKey } from '@/lib/key';
import { useCreateDeck } from '@/lib/queries';
import { useSettings } from '@/lib/settings';
import { Button, Choice, Field, Notice, optionsOf, styles } from '@/ui/kit';

/** Makes a deck, from a list if there is one. With `build`, it is then filled from the collection. */
export default function NewDeck() {
  const { build } = useLocalSearchParams<{ build?: string }>();
  const { t, cardLanguage } = useSettings();
  const [name, setName] = useState('');
  const [format, setFormat] = useState<Format>('casual');
  const [list, setList] = useState('');
  const [nameMissing, setNameMissing] = useState(false);
  const read = useMutation({ mutationFn: () => api.importDeck(list, cardLanguage) });
  const create = useCreateDeck();
  const key = useRef({ body: '', key: '' });

  const save = (cards: DeckContent['cards']) => {
    const content = { name: name.trim(), format, cards };
    const body = JSON.stringify(content);
    if (key.current.body !== body) key.current = { body, key: newKey() };
    create.mutate(
      { content, key: key.current.key },
      { onSuccess: (deck) => router.replace({ pathname: build ? '/build/[id]' : '/deck/[id]', params: { id: deck.id } }) },
    );
  };
  const entries = (found: NonNullable<typeof read.data>) =>
    found.cards.map(({ scryfall_id, quantity, board }) => ({ scryfall_id, quantity, board }));
  const submit = () => {
    setNameMissing(!name.trim());
    if (!name.trim()) return;
    if (!list.trim()) return save([]);
    read.mutate(undefined, { onSuccess: (found) => found.unknown.length || save(entries(found)) });
  };

  const error = read.error ?? create.error;
  const unknown = read.data?.unknown ?? [];
  return (
    <ScrollView keyboardShouldPersistTaps="handled">
      <View style={styles.page}>
        <Field label={t.deckName} value={name} onChangeText={setName} maxLength={100} />
        {nameMissing ? <Notice danger>{t.nameMissing}</Notice> : null}
        <Choice label={t.format} value={format} options={optionsOf(t.formats)} onChange={setFormat} />
        {build ? null : (
          <Field
            label={t.list}
            hint={t.listHint}
            value={list}
            onChangeText={(text) => {
              setList(text);
              read.reset();
            }}
            multiline
            maxLength={60000}
          />
        )}
        {error ? <Notice danger>{t.errors[codeOf(error)]}</Notice> : null}
        {unknown.length ? <Notice danger>{t.unknownLines(unknown)}</Notice> : null}
        <View style={styles.line}>
          <Button label={t.create} onPress={submit} busy={read.isPending || create.isPending} />
          {unknown.length ? <Button label={t.createWithout} kind="plain" onPress={() => save(entries(read.data!))} busy={create.isPending} /> : null}
        </View>
      </View>
    </ScrollView>
  );
}
