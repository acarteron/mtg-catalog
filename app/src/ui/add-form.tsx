import { useRef, useState } from 'react';
import { ScrollView, View } from 'react-native';

import { type Addition, type Card, codeOf, type Condition, type Finish } from '@/api/client';
import { copyLanguages, defaultFinish, parseQuantity } from '@/lib/input';
import { newKey } from '@/lib/key';
import { useAdd } from '@/lib/queries';
import { cardImages, cardName } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { BottomBar, Button, CardImage, Choice, Field, Label, Notice, optionsOf, styles } from './kit';

type Props = { card: Card; asked: string; /** Whether the name was read on the card, or the card chosen by hand. */ sure: boolean; onAdded: (text: string) => void; onCancel: () => void };

/** Shows the card that was found, and asks what the copies are like before adding them. */
export function AddForm({ card, asked, sure, onAdded, onCancel }: Props) {
  const t = useTexts();
  const possible = copyLanguages(card, asked);
  const [quantity, setQuantity] = useState('1');
  const [condition, setCondition] = useState<Condition>('NM');
  const [finish, setFinish] = useState<Finish>(defaultFinish(card));
  const [language, setLanguage] = useState(possible[0]);
  const [badQuantity, setBadQuantity] = useState(false);
  const add = useAdd();
  // One key for one addition, however many times it is sent: the server then counts it once.
  const sent = useRef({ body: '', key: '' });

  const submit = () => {
    const n = parseQuantity(quantity);
    setBadQuantity(n === null);
    if (n === null) return;
    const addition: Addition = { scryfall_id: card.scryfall_id, quantity: n, condition, finish, language };
    const body = JSON.stringify(addition);
    if (sent.current.body !== body) sent.current = { body, key: newKey() };
    add.mutate(
      { addition, key: sent.current.key },
      { onSuccess: () => onAdded(t.added(n, cardName(card))) },
    );
  };

  return (
    <View style={{ flex: 1 }}>
      <ScrollView keyboardShouldPersistTaps="handled">
        <View style={styles.page}>
          <View style={[styles.line, { alignItems: 'flex-start' }]}>
            <CardImage uri={cardImages(card)?.normal} width={150} name={cardName(card)} />
            <View style={{ gap: 6, flexShrink: 1, flexGrow: 1, flexBasis: 150 }}>
              <Label tone="title">{cardName(card)}</Label>
              {cardName(card) !== card.name ? <Label tone="muted">{card.name}</Label> : null}
              <Label>{t.printing(card.set_name, card.set, card.collector_number)}</Label>
              {card.prices.map((p) => (
                <Label key={p.finish}>{t.finishPrice(t.finishes[p.finish], t.price(p))}</Label>
              ))}
            </View>
          </View>
          {card.lang !== asked ? (
            <Notice>{t.otherLanguage(t.language(asked), t.language(card.lang))}</Notice>
          ) : null}
          {sure ? null : <Notice>{t.checkName}</Notice>}
          <Field label={t.quantity} value={quantity} onChangeText={setQuantity} inputMode="numeric" selectTextOnFocus />
          {badQuantity ? <Notice danger>{t.badQuantity}</Notice> : null}
          <Choice label={t.condition} value={condition} options={optionsOf(t.conditions)} onChange={setCondition} />
          <Choice
            label={t.finish}
            value={finish}
            options={card.prices.map((p) => ({ value: p.finish, label: t.finishes[p.finish] }))}
            onChange={setFinish}
          />
          {possible.length > 1 ? (
            <Choice
              label={t.copyLanguage}
              value={language}
              options={possible.map((l) => ({ value: l, label: t.language(l) }))}
              onChange={setLanguage}
            />
          ) : null}
        </View>
      </ScrollView>
      <BottomBar>
        {add.isError ? <Notice danger>{t.errors[codeOf(add.error)]}</Notice> : null}
        <View style={styles.line}>
          <Button label={t.add} onPress={submit} busy={add.isPending} />
          <Button label={t.cancel} kind="plain" onPress={onCancel} />
        </View>
      </BottomBar>
    </View>
  );
}
