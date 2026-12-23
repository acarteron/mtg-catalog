import { Image, type ImageStyle } from 'expo-image';
import { useState } from 'react';

import { picture } from '@/lib/picture';
import { useTexts } from '@/lib/settings';
import { splitSymbols, symbolUri } from '@/lib/symbols';
import { Label } from './kit';

// verticalAlign: browsers only, phones centre a picture in its line by themselves.
const inline = { width: 16, height: 16, marginHorizontal: 1, verticalAlign: 'middle' } as ImageStyle;

/** A text of a card or a mana cost, with its symbols drawn. */
export function CardText({ children, tone }: { children: string; tone?: 'strong' }) {
  return (
    <Label tone={tone} style={{ lineHeight: 22 }}>
      {splitSymbols(children).map((part, i) => (typeof part === 'string' ? part : <Symbol key={i} code={part.symbol} />))}
    </Label>
  );
}

function Symbol({ code }: { code: string }) {
  const t = useTexts();
  const [failed, setFailed] = useState(false);
  // Without the picture (offline, new symbol), the code still says it.
  if (failed) return `{${code}}`;
  return (
    <Image
      source={picture(symbolUri(code))}
      alt={t.symbol(code)}
      accessibilityLabel={t.symbol(code)}
      onError={() => setFailed(true)}
      contentFit="contain"
      style={inline}
    />
  );
}
