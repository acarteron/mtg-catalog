import { Image, type ImageStyle } from 'expo-image';
import { useState } from 'react';
import { Platform, useWindowDimensions } from 'react-native';

import { picture } from '@/lib/picture';
import { useTexts } from '@/lib/settings';
import { splitSymbols, spoken, symbolUri } from '@/lib/symbols';
import { Label } from './kit';

// verticalAlign: browsers only, phones centre a picture in its line by themselves.
const inline = { marginHorizontal: 1, verticalAlign: 'middle' } as ImageStyle;

const inBrowser = Platform.OS === 'web';

/** A text of a card or a mana cost, with its symbols drawn. */
export function CardText({ children, tone }: { children: string; tone?: 'strong' }) {
  const t = useTexts();
  const parts = splitSymbols(children);
  // Browsers read a picture in its place. Phones read it apart: there the whole text carries the words.
  const words = inBrowser ? undefined : spoken(parts, t.symbol);
  return (
    <Label tone={tone} accessibilityLabel={words} style={{ lineHeight: 22 }}>
      {parts.map((part, i) => (typeof part === 'string' ? part : <Symbol key={i} code={part.symbol} />))}
    </Label>
  );
}

function Symbol({ code }: { code: string }) {
  const t = useTexts();
  const { fontScale } = useWindowDimensions();
  const [failed, setFailed] = useState(false);
  // Without the picture (offline, new symbol), the code still says it.
  if (failed) return `{${code}}`;
  return (
    <Image
      source={picture(symbolUri(code))}
      alt={inBrowser ? t.symbol(code) : undefined}
      accessibilityLabel={inBrowser ? t.symbol(code) : undefined}
      onError={() => setFailed(true)}
      contentFit="contain"
      style={[inline, { width: 16 * fontScale, height: 16 * fontScale }]}
    />
  );
}
