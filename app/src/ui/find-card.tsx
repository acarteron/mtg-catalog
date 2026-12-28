import { useQuery } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { ActivityIndicator, Pressable, View } from 'react-native';

import { api, type Card, type CardName, codeOf, type ErrorCode } from '@/api/client';
import { cleanNumber, cleanSet } from '@/lib/input';
import { canRead } from '@/lib/reader';
import { cardImages, cardName } from '@/lib/rows';
import { useSettings, useTexts } from '@/lib/settings';
import { ByPhoto } from './by-photo';
import { Button, CardImage, Choice, Field, Label, Notice, styles, useTheme } from './kit';

type Mode = 'photo' | 'number' | 'name';

/** What the user typed and chose in FindCard, kept by the screen while it shows something else. */
export function useFinder(first: Mode = canRead ? 'photo' : 'number') {
  const [mode, setMode] = useState<Mode>(first);
  const [lang, setLang] = useState(useSettings().cardLanguage);
  const [set, setSet] = useState('');
  const [number, setNumber] = useState('');
  // The editions a photo can be, or [] when the card was not recognized.
  const [editions, setEditions] = useState<Card[] | null>(null);
  /** Ready for the next card. The set stays: cards are often entered set by set. */
  const next = () => {
    setNumber('');
    setEditions(null);
  };
  return { mode, setMode, lang, setLang, set, setSet, number, setNumber, editions, setEditions, next };
}

type Props = {
  finder: ReturnType<typeof useFinder>;
  /** `asked` is the language looked for or read, `sure` is false when the name could not be checked. */
  onFound: (card: Card, asked: string, sure: boolean) => void;
  /** Takes a card by its name alone, whatever the edition. */
  onName?: (n: CardName) => void;
};

/** Finds a card by photo, by number or by name. */
export function FindCard({ finder: f, onFound, onName }: Props) {
  const t = useTexts();
  const languages = Object.entries(t.languages).map(([value, label]) => ({ value, label }));
  const found = (card: Card) => onFound(card, f.lang, true);
  return (
    <>
      <Choice
        label={t.search}
        value={f.mode}
        options={[
          ...(canRead ? [{ value: 'photo' as const, label: t.byPhoto }] : []),
          { value: 'number', label: t.byNumber },
          { value: 'name', label: t.byName },
        ]}
        onChange={(m) => {
          f.setMode(m);
          f.setEditions(null);
        }}
      />
      {f.mode === 'photo' ? null : <Choice label={t.cardLanguage} value={f.lang} options={languages} onChange={f.setLang} />}
      {f.mode === 'number' ? <ByNumber {...f} onFound={found} /> : null}
      {f.mode === 'name' ? <ByName lang={f.lang} onFound={found} onName={onName} /> : null}
      {f.mode === 'photo' && f.editions?.length ? (
        <>
          <Label tone="strong">{t.whichSet(cardName(f.editions[0]))}</Label>
          <Editions cards={f.editions} onPress={(c) => onFound(c, c.lang, true)} />
          <Button label={t.anotherPhoto} kind="plain" onPress={() => f.setEditions(null)} />
        </>
      ) : f.mode === 'photo' ? (
        <>
          {f.editions ? <Notice danger>{t.unrecognized}</Notice> : null}
          <ByPhoto
            lang={f.lang}
            onFound={onFound}
            onUnsure={(r) => {
              f.setEditions(r?.candidates ?? []);
              if (r?.candidates.length) return;
              f.setSet(r?.read.set.toUpperCase() ?? '');
              f.setNumber(r?.read.collector_number ?? '');
            }}
          />
        </>
      ) : null}
    </>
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

function ByName({ lang, onFound, onName }: { lang: string; onFound: (c: Card) => void; onName?: (n: CardName) => void }) {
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
            <Result key={n.oracle_id} image={n.image} title={n.name} detail={n.type_line} onPress={() => (onName ? onName(n) : setChosen(n))} />
          ))
        : null}
      {chosen ? <Label tone="strong">{t.whichSet(chosen.name)}</Label> : null}
      {chosen && printings.data ? <Editions cards={printings.data} onPress={onFound} /> : null}
    </>
  );
}

function Editions({ cards, onPress }: { cards: Card[]; onPress: (c: Card) => void }) {
  const t = useTexts();
  return cards.map((c) => (
    <Result
      key={c.scryfall_id}
      image={cardImages(c)?.small}
      title={t.printing(c.set_name, c.set, c.collector_number)}
      detail={`${cardName(c)}, ${t.language(c.lang).toLowerCase()}`}
      onPress={() => onPress(c)}
    />
  ));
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
