import { useQuery } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { ActivityIndicator, Pressable, ScrollView, View } from 'react-native';

import { api, type Card, type CardName, codeOf, type ErrorCode } from '@/api/client';
import { cleanNumber, cleanSet } from '@/lib/input';
import { cardImages, cardName } from '@/lib/rows';
import { useSettings, useTexts } from '@/lib/settings';
import { AddForm } from '@/ui/add-form';
import { Button, CardImage, Choice, Field, Label, Notice, styles, useTheme } from '@/ui/kit';

type Mode = 'number' | 'name';

export default function Add() {
  const { t, cardLanguage } = useSettings();
  const [mode, setMode] = useState<Mode>('number');
  const [lang, setLang] = useState(cardLanguage);
  const [set, setSet] = useState('');
  const [number, setNumber] = useState('');
  const [found, setFound] = useState<Card | null>(null);
  const [added, setAdded] = useState('');

  const languages = Object.entries(t.languages).map(([value, label]) => ({ value, label }));
  const show = (card: Card) => {
    setAdded('');
    setFound(card);
  };

  if (found) {
    return (
      <ScrollView keyboardShouldPersistTaps="handled">
        <View style={styles.page}>
          <AddForm
            card={found}
            asked={lang}
            onCancel={() => setFound(null)}
            onAdded={(text) => {
              setAdded(text);
              setFound(null);
              // The set stays: cards are often entered set by set.
              setNumber('');
            }}
          />
        </View>
      </ScrollView>
    );
  }
  return (
    <ScrollView keyboardShouldPersistTaps="handled">
      <View style={styles.page}>
        {added ? <Notice>{added}</Notice> : null}
        <Choice
          label={t.search}
          value={mode}
          options={[
            { value: 'number', label: t.byNumber },
            { value: 'name', label: t.byName },
          ]}
          onChange={setMode}
        />
        <Choice label={t.cardLanguage} value={lang} options={languages} onChange={setLang} />
        {mode === 'number' ? (
          <ByNumber {...{ set, setSet, number, setNumber, lang }} onFound={show} />
        ) : (
          <ByName lang={lang} onFound={show} />
        )}
      </View>
    </ScrollView>
  );
}

type ByNumberProps = {
  set: string; setSet: (s: string) => void; number: string; setNumber: (s: string) => void; lang: string; onFound: (c: Card) => void;
};

function ByNumber({ set, setSet, number, setNumber, lang, onFound }: ByNumberProps) {
  const [busy, setBusy] = useState(false);
  const t = useTexts();
  const [error, setError] = useState<ErrorCode | 'missing' | null>(null);
  const submit = async () => {
    if (busy) return;
    if (!cleanSet(set) || !cleanNumber(number)) return setError('missing');
    setBusy(true);
    setError(null);
    try {
      onFound((await api.resolve(cleanSet(set), cleanNumber(number), lang)).card);
    } catch (e) {
      setError(codeOf(e));
    }
    setBusy(false);
  };
  return (
    <>
      <Field label={t.set} value={set} onChangeText={setSet} placeholder="MH3" autoCapitalize="characters" hint={t.setHint} onSubmitEditing={submit} />
      <Field label={t.number} value={number} onChangeText={setNumber} placeholder="0123/303" autoCapitalize="none" onSubmitEditing={submit} />
      {error ? <Notice danger>{error === 'missing' ? t.missingNumber : t.errors[error]}</Notice> : null}
      <Button label={t.find} onPress={submit} busy={busy} />
    </>
  );
}

function useDelayed(text: string): string {
  const [late, setLate] = useState(text);
  useEffect(() => {
    const timer = setTimeout(() => setLate(text), 250);
    return () => clearTimeout(timer);
  }, [text]);
  return late;
}

function ByName({ lang, onFound }: { lang: string; onFound: (c: Card) => void }) {
  const t = useTexts();
  const [text, setText] = useState('');
  const [chosen, setChosen] = useState<CardName | null>(null);
  const q = useDelayed(text.trim());
  const names = useQuery({
    queryKey: ['search', q],
    queryFn: () => api.search(q),
    enabled: !chosen && (q.match(/[\p{L}\p{N}]/gu)?.length ?? 0) >= 2,
  });
  const printings = useQuery({
    queryKey: ['printings', chosen?.oracle_id, lang],
    queryFn: () => api.printings(chosen!.oracle_id, lang),
    enabled: !!chosen,
  });
  const active = chosen ? printings : names;

  return (
    <>
      <Field
        label={t.name}
        value={text}
        onChangeText={(s) => {
          setText(s);
          setChosen(null);
        }}
        hint={t.nameHint}
      />
      {active.isError ? <Notice danger>{t.errors[codeOf(active.error)]}</Notice> : null}
      {active.isLoading ? <ActivityIndicator accessibilityLabel={t.loading} /> : null}
      {!chosen && names.data?.length === 0 ? <Label tone="muted">{t.noCard}</Label> : null}
      {!chosen
        ? names.data?.map((n) => (
            <Result key={n.oracle_id} image={n.image} title={n.name} detail={n.type_line} onPress={() => setChosen(n)} />
          ))
        : null}
      {chosen ? <Label tone="strong">{t.whichSet(chosen.name)}</Label> : null}
      {chosen
        ? printings.data?.map((c) => (
            <Result
              key={c.scryfall_id}
              image={cardImages(c)?.small}
              title={t.printing(c.set_name, c.set, c.collector_number)}
              detail={`${cardName(c)}, ${t.language(c.lang).toLowerCase()}`}
              onPress={() => onFound(c)}
            />
          ))
        : null}
    </>
  );
}

type ResultProps = { image?: string | null; title: string; detail: string; onPress: () => void };

function Result({ image, title, detail, onPress }: ResultProps) {
  const t = useTheme();
  return (
    <Pressable
      role="button"
      accessibilityLabel={`${title}, ${detail}`}
      onPress={onPress}
      style={[styles.row, { backgroundColor: t.surface, borderColor: t.border }]}>
      <CardImage uri={image} width={44} name="" />
      <View style={styles.grow}>
        <Label tone="strong">{title}</Label>
        <Label tone="muted">{detail}</Label>
      </View>
    </Pressable>
  );
}
