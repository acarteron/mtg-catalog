import type { PropsWithChildren, ReactNode } from 'react';
import { ActivityIndicator, Pressable, View } from 'react-native';

import { type Card, codeOf } from '@/api/client';
import { useCard } from '@/lib/queries';
import { cardImages, cardName, type Row } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { CardText } from './card-text';
import { Faces } from './faces';
import { Button, CardImage, Label, Notice, styles, useTheme } from './kit';

type Props = PropsWithChildren<{
  image: string | null | undefined;
  /** Null for a card withdrawn from the catalogue. */
  name: string | null | undefined;
  mana?: string;
  /** Under the name, one line each. */
  lines?: string[];
  /** What is wrong with the card. */
  warning?: string;
  /** At the end of the row, such as a price or buttons. */
  right?: ReactNode;
  /** Whether the children show. Absent when touching the card does something else than unfold it. */
  open?: boolean;
  onPress: () => void;
}>;

/** A card in a list, the same everywhere. */
export function CardRow({ image, name, mana, lines = [], warning, right, open, onPress, children }: Props) {
  const t = useTexts();
  const theme = useTheme();
  return (
    <View style={[styles.row, { backgroundColor: theme.surface, borderColor: theme.border, flexWrap: 'wrap' }]}>
      <Pressable role="button" aria-expanded={open} onPress={onPress} style={[styles.grow, { flexDirection: 'row', gap: 12, alignItems: 'center', minHeight: 44 }]}>
        <CardImage uri={image} width={44} name="" />
        <View style={styles.grow}>
          <Label tone="strong">{name ?? t.withdrawn}</Label>
          {mana ? <CardText>{mana}</CardText> : null}
          {lines.filter(Boolean).map((line) => <Label key={line} tone="muted">{line}</Label>)}
        </View>
        {open === undefined ? null : <Chevron up={open} />}
      </Pressable>
      {right}
      {warning ? <Label tone="danger" style={{ width: '100%' }}>{warning}</Label> : null}
      {open ? <View style={{ width: '100%', gap: 12 }}>{children}</View> : null}
    </View>
  );
}

/** Tells that the row unfolds. Drawn: a sign would be read aloud. */
function Chevron({ up }: { up: boolean }) {
  const theme = useTheme();
  return (
    <View
      style={{
        width: 9, height: 9, borderColor: theme.control, borderRightWidth: 2, borderBottomWidth: 2, marginHorizontal: 4,
        transform: [{ translateY: up ? 2 : -2 }, { rotate: up ? '225deg' : '45deg' }],
      }}
    />
  );
}

/** Copies in a deck, with a button on each side. Without any copy, only the one to add. */
export function Stepper({ name, quantity, onStep }: { name: string; quantity: number; onStep: (n: 1 | -1) => void }) {
  const t = useTexts();
  return (
    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8 }}>
      {quantity ? (
        <>
          <Button label="−" name={t.oneLess(name)} kind="plain" onPress={() => onStep(-1)} />
          <Label tone="strong" aria-live="polite">{String(quantity)}</Label>
        </>
      ) : null}
      <Button label="+" name={t.oneMore(name)} kind="plain" onPress={() => onStep(1)} />
    </View>
  );
}

/** The large picture, and all that is written on the card. */
export function CardDetails({ card }: { card: Card }) {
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

/** The same for a card of the collection, of which only a summary is kept: the rest is asked for. */
export function RowDetails({ row }: { row: Row }) {
  const t = useTexts();
  const { data, isError, error, isLoading } = useCard(row);
  if (data) return <CardDetails card={data.card} />;
  if (isError) return <Notice danger>{t.errors[codeOf(error)]}</Notice>;
  return isLoading ? <ActivityIndicator accessibilityLabel={t.loading} /> : null;
}
