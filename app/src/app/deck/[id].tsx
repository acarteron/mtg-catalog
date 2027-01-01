import { useMutation } from '@tanstack/react-query';
import { router, Stack, useLocalSearchParams } from 'expo-router';
import { type ReactNode, useMemo, useState } from 'react';
import { SectionList, View } from 'react-native';

import { api, type Board, type Card, codeOf, type DeckProblem } from '@/api/client';
import { addCopies, boards, boardsFor, type DeckEditor, type Face, faceOf, isBasic, moveCopies, neededByCard, sizeOf, typeOf, typeOrder } from '@/lib/decks';
import { useCollection, useRemoveDeck } from '@/lib/queries';
import { cardName, copiesByCard } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import type { Texts } from '@/lib/texts';
import { useWide } from '@/lib/view';
import { CardDetails, CardRow, Stepper } from '@/ui/card-row';
import { Curve } from '@/ui/curve';
import { FindCard, useFinder } from '@/ui/find-card';
import { Button, CardImage, Choice, Field, Label, Notice, optionsOf, styles } from '@/ui/kit';
import { DeckError, WithDeck } from '@/ui/with-deck';

export default function DeckScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  return <WithDeck id={id}>{(editor) => <Editor editor={editor} />}</WithDeck>;
}

type Line = { id: string; quantity: number; board: Board; face: Face | null; card: Card | null };
type Section = { key: string; title: string; data: Line[] };

function Editor({ editor }: { editor: DeckEditor }) {
  const t = useTexts();
  // Cards just added, which the server has not sent back yet.
  const [fresh, setFresh] = useState<Record<string, Face>>({});
  const [open, setOpen] = useState('');
  const { deck, content } = editor;

  const faces: Record<string, Face> = { ...fresh };
  for (const e of deck.cards) if (e.card) faces[e.scryfall_id] = faceOf(e.card);
  const cards = new Map(deck.cards.map((e) => [e.scryfall_id, e.card]));
  const lines: Line[] = content.cards.map((e) => ({ id: e.scryfall_id, quantity: e.quantity, board: e.board, face: faces[e.scryfall_id] ?? null, card: cards.get(e.scryfall_id) ?? null }));
  lines.sort((a, b) => (a.face?.name ?? '').localeCompare(b.face?.name ?? ''));

  // Said only where the collection does not have enough.
  const collection = useCollection().data;
  const copies = useMemo(() => collection && copiesByCard(collection), [collection]);
  const needed = neededByCard(content, (id) => cards.get(id)?.oracle_id);
  const owned = ({ card, board }: Line) => {
    if (!copies || !card || board === 'maybe' || isBasic(card.type_line)) return '';
    const [has, asked] = [copies.get(card.oracle_id) ?? 0, needed.get(card.oracle_id) ?? 0];
    return has < asked ? t.owned(has, asked) : '';
  };

  const warnings = new Map<string, string>();
  for (const p of deck.problems) if (p.scryfall_id) warnings.set(p.scryfall_id, [warnings.get(p.scryfall_id), problemText(t, p, faces)].filter(Boolean).join('\n'));

  const wide = useWide();
  const curve = deck.stats.curve.some((n) => n > 0) ? <Curve counts={deck.stats.curve} /> : null;

  const count = (some: Line[]) => some.reduce((n, l) => n + l.quantity, 0);

  const sections: Section[] = boards.flatMap((board) => {
    const here = lines.filter((l) => l.board === board);
    if (board !== 'main') return here.length ? [{ key: board, title: `${t.boards[board]} (${count(here)})`, data: here }] : [];
    return typeOrder.flatMap((type) => {
      const some = here.filter((l) => (l.face?.type ?? 'other') === type);
      return some.length ? [{ key: type, title: `${t.types[type]} (${count(some)})`, data: some }] : [];
    });
  });

  return (
    <>
      <Stack.Screen options={{ title: content.name }} />
      <SectionList
        sections={sections}
        keyExtractor={(l) => l.board + l.id}
        renderSectionHeader={({ section }) => (
          <View role="heading" style={{ paddingTop: 12 }}>
            <Label tone="strong">{section.title}</Label>
          </View>
        )}
        renderItem={({ item }) => (
          <CardLine line={item} editor={editor} owned={owned(item)} warning={warnings.get(item.id)} open={open === item.board + item.id} onOpen={(o) => setOpen(o ? item.board + item.id : '')} />
        )}
        // On a phone the cards come first.
        ListFooterComponent={wide ? undefined : <View style={{ paddingTop: 12 }}>{curve}</View>}
        ListHeaderComponent={
          <Header editor={editor} curve={wide ? curve : null} size={sizeOf(content)} onNew={(id, face) => setFresh((f) => ({ ...f, [id]: face }))} />
        }
        stickySectionHeadersEnabled={false}
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={[styles.page, { gap: 8 }]}
      />
    </>
  );
}

const problemText = (t: Texts, p: DeckProblem, faces: Record<string, Face>) =>
  t.problem(p.code, faces[p.scryfall_id ?? '']?.name ?? t.withdrawn, p.count ?? 0, p.limit ?? 0);

type HeaderProps = { editor: DeckEditor; curve: ReactNode; size: number; onNew: (id: string, face: Face) => void };

function Header({ editor, curve, size, onNew }: HeaderProps) {
  const t = useTexts();
  const { deck, content } = editor;
  const [panel, setPanel] = useState<'add' | 'edit' | 'text' | 'remove' | null>(null);
  const [more, setMore] = useState(false);
  const toggle = (p: typeof panel) => setPanel(panel === p ? null : p);
  const text = useMutation({ mutationFn: () => api.exportDeck(deck.id) });
  const remove = useRemoveDeck(deck.id);
  const { stats, problems } = deck;
  // Those of a card are said on its row.
  const general = problems.filter((p) => !p.scryfall_id);
  const toFix = new Set(problems.map((p) => p.scryfall_id).filter(Boolean)).size;

  return (
    <View style={{ gap: 16 }}>
      <View>
        <Label tone="muted">{[t.formats[content.format], t.cardCount(size), editor.saving ? t.saving : ''].filter(Boolean).join(', ')}</Label>
        <Label tone="muted">{t.deckValue(t.euros(stats.total_eur_cents), stats.estimated_copies, stats.unpriced_copies)}</Label>
      </View>
      <DeckError editor={editor} />
      <View style={styles.line}>
        <Button label={t.fromCollection} onPress={() => router.push({ pathname: '/build/[id]', params: { id: deck.id } })} />
        <Button label={panel === 'add' ? t.closeAdd : t.addToDeck} kind="plain" onPress={() => toggle('add')} />
        <Button
          label={more ? t.less : t.more}
          kind="plain"
          expanded={more}
          onPress={() => {
            setMore(!more);
            if (panel !== 'add') setPanel(null);
          }}
        />
      </View>
      {more ? (
        <View style={styles.line}>
          <Button label={t.editDeck} kind="plain" onPress={() => toggle('edit')} />
          <Button
            label={t.exportDeck}
            kind="plain"
            busy={text.isPending}
            onPress={() => (panel === 'text' ? setPanel(null) : text.mutate(undefined, { onSettled: () => setPanel('text') }))}
          />
          <Button label={t.removeDeck} kind="danger" onPress={() => toggle('remove')} />
        </View>
      ) : null}
      {panel === 'add' ? <AddPanel editor={editor} onNew={onNew} /> : null}
      {panel === 'edit' ? <EditPanel editor={editor} onDone={() => setPanel(null)} /> : null}
      {panel === 'text' && text.data !== undefined ? (
        <Field label={t.exported} value={text.data} multiline readOnly selectTextOnFocus />
      ) : null}
      {panel === 'text' && text.isError ? <Notice danger>{t.errors[codeOf(text.error)]}</Notice> : null}
      {panel === 'remove' ? (
        <>
          <Label tone="strong">{t.confirmRemoveDeck(content.name)}</Label>
          {remove.isError ? <Notice danger>{t.errors[codeOf(remove.error)]}</Notice> : null}
          <View style={styles.line}>
            <Button label={t.yesRemove} kind="danger" busy={remove.isPending} onPress={() => remove.mutate(undefined, { onSuccess: () => router.dismissTo('/decks') })} />
            <Button label={t.keep} kind="plain" onPress={() => setPanel(null)} />
          </View>
        </>
      ) : null}
      {problems.length ? (
        <Notice>
          {[...general.map((p) => problemText(t, p, {})), toFix ? t.toFix(toFix) : ''].filter(Boolean).join('\n')}
        </Notice>
      ) : deck.format !== 'casual' ? (
        <Label tone="muted">{t.legal(t.formats[deck.format])}</Label>
      ) : null}
      {curve}
    </View>
  );
}

function EditPanel({ editor, onDone }: { editor: DeckEditor; onDone: () => void }) {
  const t = useTexts();
  const [name, setName] = useState(editor.content.name);
  const [format, setFormat] = useState(editor.content.format);
  return (
    <>
      <Field label={t.deckName} value={name} onChangeText={setName} maxLength={100} />
      {name.trim() ? null : <Notice danger>{t.nameMissing}</Notice>}
      <Choice label={t.format} value={format} options={optionsOf(t.formats)} onChange={setFormat} />
      <View style={styles.line}>
        <Button
          label={t.save}
          onPress={() => {
            if (!name.trim()) return;
            editor.edit((c) => ({ ...c, name: name.trim(), format }));
            onDone();
          }}
        />
        <Button label={t.cancel} kind="plain" onPress={onDone} />
      </View>
    </>
  );
}

function AddPanel({ editor, onNew }: { editor: DeckEditor; onNew: HeaderProps['onNew'] }) {
  const t = useTexts();
  const finder = useFinder('name');
  const [board, setBoard] = useState<Board>('main');
  const [found, setFound] = useState<{ card: Card; sure: boolean } | null>(null);
  const [added, setAdded] = useState('');
  const add = (id: string, face: Face) => {
    onNew(id, face);
    editor.edit((c) => addCopies(c, id, board, 1));
    setAdded(t.addedToDeck(face.name));
    setFound(null);
    finder.next();
  };
  return (
    <>
      <Choice label={t.board} value={board} options={boardsFor(editor.content.format, editor.content.cards).map((value) => ({ value, label: t.boards[value] }))} onChange={setBoard} />
      {added ? <Notice>{added}</Notice> : null}
      {found ? (
        <>
          <CardImage uri={faceOf(found.card).image} width={146} name={cardName(found.card)} />
          <Label tone="strong">{cardName(found.card)}</Label>
          <Label tone="muted">{t.printing(found.card.set_name, found.card.set, found.card.collector_number)}</Label>
          {found.sure ? null : <Notice>{t.checkName}</Notice>}
          <View style={styles.line}>
            <Button label={t.addThis} onPress={() => add(found.card.scryfall_id, faceOf(found.card))} />
            <Button label={t.cancel} kind="plain" onPress={() => setFound(null)} />
          </View>
        </>
      ) : (
        <FindCard
          finder={finder}
          onFound={(card, _, sure) => {
            setAdded('');
            setFound({ card, sure });
          }}
          onName={(n) => add(n.scryfall_id, { name: n.name, type: typeOf(n.type_line), mana: n.mana_cost, image: n.image || null })}
        />
      )}
    </>
  );
}

type CardLineProps = { line: Line; editor: DeckEditor; owned?: string; warning?: string; open: boolean; onOpen: (open: boolean) => void };

function CardLine({ line, editor, owned = '', warning, open, onOpen }: CardLineProps) {
  const t = useTexts();
  const { id, board, face, card } = line;
  return (
    <CardRow
      image={face?.image}
      name={face?.name}
      mana={face?.mana}
      lines={[owned]}
      warning={warning}
      right={<Stepper name={face?.name ?? t.withdrawn} quantity={line.quantity} onStep={(n) => editor.edit((c) => addCopies(c, id, board, n))} />}
      open={open}
      onPress={() => onOpen(!open)}>
      {card ? <CardDetails card={card} /> : null}
      <Choice
        label={t.board}
        value={board}
        options={boardsFor(editor.content.format, editor.content.cards).map((value) => ({ value, label: t.boards[value] }))}
        onChange={(to) => {
          editor.edit((c) => moveCopies(c, id, board, to));
          onOpen(false);
        }}
      />
    </CardRow>
  );
}
