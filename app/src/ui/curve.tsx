import { View } from 'react-native';

import { useTexts } from '@/lib/settings';
import { Label, useTheme } from './kit';

const height = 72;

/** How many cards cost 0, 1, 2... mana, the last bar being 7 and more. Lands are left out. */
export function Curve({ counts }: { counts: number[] }) {
  const t = useTexts();
  const theme = useTheme();
  const most = Math.max(...counts, 1);
  return (
    <View role="group" aria-label={t.curve} style={{ gap: 4, maxWidth: 360 }}>
      <Label tone="strong">{t.curve}</Label>
      <View style={{ flexDirection: 'row', gap: 8 }}>
        {counts.map((n, i) => {
          const cost = i === counts.length - 1 ? `${i}+` : String(i);
          return (
            <View key={i} accessible accessibilityLabel={t.curveBar(cost, n)} style={{ flex: 1, alignItems: 'center', justifyContent: 'flex-end' }}>
              <View style={{ alignSelf: 'stretch', alignItems: 'center' }}>
                {n ? <Label tone="muted">{String(n)}</Label> : null}
                <View
                  style={{
                    height: (n / most) * height, width: '100%', maxWidth: 24, backgroundColor: theme.accent,
                    borderTopLeftRadius: 4, borderTopRightRadius: 4,
                  }}
                />
              </View>
              <View style={{ height: 1, alignSelf: 'stretch', backgroundColor: theme.border }} />
              <Label tone="muted">{cost}</Label>
            </View>
          );
        })}
      </View>
    </View>
  );
}
