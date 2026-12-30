import { useMutation } from '@tanstack/react-query';
import { router, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { ActivityIndicator, Pressable, SectionList, View } from 'react-native';

import { api, type Board, type Card, codeOf } from '@/api/client';
import { addCopies, boards, type DeckEditor, type Face, faceOf, moveCopies, typeOf, typeOrder } from '@/lib/decks';
import { useDeck, useRemoveDeck } from '@/lib/queries';
import { cardImages, cardName } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { CardText } from '@/ui/card-text';
import { Curve } from '@/ui/curve';
import { Faces } from '@/ui/faces';
import { FindCard, useFinder } from '@/ui/find-card';
import { Button, CardImage, Choice, Field, Label, Notice, optionsOf, styles, useTheme } from '@/ui/kit';

export default function DeckScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const t = useTexts();
  const { editor, query } = useDeck(id);
  if (editor) return <Editor editor={editor} />;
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
    <SectionList
      sections={sections}
      keyExtractor={(l) => l.board + l.id}
      renderSectionHeader={({ section }) => (
        <View role="heading" style={{ paddingTop: 12 }}>
          <Label tone="strong">{section.title}</Label>
        </View>
      )}
      renderItem={({ item }) => (
        <CardLine line={item} editor={editor} open={open === item.board + item.id} onOpen={(o) => setOpen(o ? item.board + item.id : '')} />
      )}
      ListHeaderComponent={
        <Header editor={editor} faces={faces} size={count(lines.filter((l) => l.board === 'main' || l.board === 'commander'))} onNew={(id, face) => setFresh((f) => ({ ...f, [id]: face }))} />
      }
      stickySectionHeadersEnabled={false}
      keyboardShouldPersistTaps="handled"
      contentContainerStyle={[styles.page, { gap: 8 }]}
    />
  );
}

type HeaderProps = { editor: DeckEditor; faces: Record<string, Face>; size: number; onNew: (id: string, face: Face) => void };

function Header({ editor, faces, size, onNew }: HeaderProps) {
  const t = useTexts();
  const { deck, content, error } = editor;
  const [panel, setPanel] = useState<'add' | 'edit' | 'text' | 'remove' | null>(null);
  const toggle = (p: typeof panel) => setPanel(panel === p ? null : p);
  const text = useMutation({ mutationFn: () => api.exportDeck(deck.id) });
  const remove = useRemoveDeck(deck.id);
  const { stats, problems } = deck;

  return (
    <View style={{ gap: 16 }}>
      <View>
        <Label tone="title">{content.name}</Label>
        <Label tone="muted">{[t.formats[content.format], t.cardCount(size), editor.saving ? t.saving : ''].filter(Boolean).join(', ')}</Label>
        <Label tone="muted">{t.deckValue(t.euros(stats.total_eur_cents), stats.estimated_copies, stats.unpriced_copies)}</Label>
      </View>
      {error ? (
        <>
          <Notice danger>{t.errors[error]}</Notice>
          {error === 'deck_changed' ? null : <Button label={t.retry} onPress={() => void editor.flush()} busy={editor.saving} />}
        </>
      ) : null}
      <View style={styles.line}>
        <Button label={panel === 'add' ? t.closeAdd : t.addToDeck} onPress={() => toggle('add')} />
        <Button label={t.editDeck} kind="plain" onPress={() => toggle('edit')} />
        <Button
          label={t.exportDeck}
          kind="plain"
          busy={text.isPending}
          onPress={() => (panel === 'text' ? setPanel(null) : text.mutate(undefined, { onSettled: () => setPanel('text') }))}
        />
        <Button label={t.removeDeck} kind="danger" onPress={() => toggle('remove')} />
      </View>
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
          {problems.map((p) => t.problem(p.code, faces[p.scryfall_id ?? '']?.name ?? t.withdrawn, p.count ?? 0, p.limit ?? 0)).join('\n')}
        </Notice>
      ) : deck.format !== 'casual' ? (
        <Label tone="muted">{t.legal(t.formats[deck.format])}</Label>
      ) : null}
      {stats.curve.some((n) => n > 0) ? <Curve counts={stats.curve} /> : null}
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
      <Choice label={t.board} value={board} options={boards.map((value) => ({ value, label: t.boards[value] }))} onChange={setBoard} />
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

function CardLine({ line, editor, open, onOpen }: { line: Line; editor: DeckEditor; open: boolean; onOpen: (open: boolean) => void }) {
  const t = useTexts();
  const theme = useTheme();
  const { id, board, face, card } = line;
  const name = face?.name ?? t.withdrawn;
  return (
    <View style={[styles.row, { backgroundColor: theme.surface, borderColor: theme.border, flexWrap: 'wrap' }]}>
      <Pressable role="button" aria-expanded={open} onPress={() => onOpen(!open)} style={[styles.grow, { flexDirection: 'row', gap: 12, alignItems: 'center', minHeight: 44 }]}>
        <CardImage uri={face?.image} width={36} name="" />
        <View style={styles.grow}>
          <Label tone="strong">{name}</Label>
          {face?.mana ? <CardText>{face.mana}</CardText> : null}
        </View>
      </Pressable>
      <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8 }}>
        <Button label="−" name={t.oneLess(name)} kind="plain" onPress={() => editor.edit((c) => addCopies(c, id, board, -1))} />
        <Label tone="strong" aria-live="polite">{String(line.quantity)}</Label>
        <Button label="+" name={t.oneMore(name)} kind="plain" onPress={() => editor.edit((c) => addCopies(c, id, board, 1))} />
      </View>
      {open ? (
        <View style={{ width: '100%', gap: 12 }}>
          {card ? <Details card={card} /> : null}
          <Choice
            label={t.board}
            value={board}
            options={boards.map((value) => ({ value, label: t.boards[value] }))}
            onChange={(to) => {
              editor.edit((c) => moveCopies(c, id, board, to));
              onOpen(false);
            }}
          />
        </View>
      ) : null}
    </View>
  );
}

function Details({ card }: { card: Card }) {
  const t = useTexts();
  const name = cardName(card);
  return (
    <View style={[styles.line, { alignItems: 'flex-start' }]}>
      <CardImage uri={cardImages(card)?.normal} width={200} name={name} />
      <View style={{ gap: 8, flexShrink: 1, flexGrow: 1, flexBasis: 240 }}>
        {card.name !== name ? <Label tone="muted">{card.name}</Label> : null}
        <Faces card={card} />
        <Label tone="muted">{t.printing(card.set_name, card.set, card.collector_number)}</Label>
      </View>
    </View>
  );
}
