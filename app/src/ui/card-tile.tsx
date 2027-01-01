import type { PropsWithChildren } from 'react';
import { Pressable, View } from 'react-native';

import { largerImage, type Row } from '@/lib/rows';
import { useTexts } from '@/lib/settings';
import { CardImage, Label } from './kit';

type Props = PropsWithChildren<{ row: Row; width: number; /** Said by screen readers. */ name?: string; onPress?: () => void }>;

/** A card as a picture, with what is given as children under it. */
export function CardTile({ row, width, name, onPress, children }: Props) {
  const t = useTexts();
  const title = name ?? row.name ?? t.withdrawn;
  const image = <CardImage uri={largerImage(row.image)} width={width} name={onPress ? '' : title} />;
  return (
    <View style={{ width, gap: 4 }}>
      {onPress ? <Pressable role="link" accessibilityLabel={title} onPress={onPress}>{image}</Pressable> : image}
      {row.image ? null : <Label tone="strong">{row.name ?? t.withdrawn}</Label>}
      {children}
    </View>
  );
}
