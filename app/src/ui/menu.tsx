import { router, usePathname } from 'expo-router';
import { Pressable, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useTexts } from '@/lib/settings';
import { Label, useTheme } from './kit';

const parts = [
  { href: '/', text: 'collectionTab', under: /^\/($|add|card)/ },
  { href: '/decks', text: 'decksTab', under: /^\/(decks|deck|build|new-deck)/ },
  { href: '/settings', text: 'settings', under: /^\/(settings|password)/ },
] as const;

/** The parts of the app: in the header of wide windows, else at the bottom. */
export function Menu({ place }: { place: 'header' | 'bottom' }) {
  const t = useTexts();
  const theme = useTheme();
  const path = usePathname();
  const insets = useSafeAreaInsets();
  const bottom = place === 'bottom';
  // Screens with one thing to do have their own buttons there, and an arrow to leave.
  if (bottom && /^\/(add|build|card|new-deck|password)/.test(path)) return null;
  return (
    <View
      role="navigation"
      aria-label={t.menu}
      style={[
        { flexDirection: 'row' },
        bottom ? { backgroundColor: theme.surface, borderTopWidth: 1, borderColor: theme.border, paddingBottom: insets.bottom } : { gap: 4, paddingRight: 8 },
      ]}>
      {parts.map(({ href, text, under }) => {
        const here = under.test(path);
        return (
          <Pressable
            key={href}
            role="link"
            aria-current={here ? 'page' : undefined}
            accessibilityState={{ selected: here }}
            onPress={() => {
              if (path === href) return;
              // The collection stays under the other parts, for the arrow to lead back to it.
              if (path === '/') router.push(href);
              else router.dismissTo(href);
            }}
            style={[
              { minHeight: bottom ? 52 : 44, paddingHorizontal: 14, alignItems: 'center', justifyContent: 'center', borderColor: here ? theme.accent : 'transparent' },
              bottom ? { flex: 1, borderTopWidth: 3 } : { borderBottomWidth: 3 },
            ]}>
            <Label tone="strong" style={{ color: here ? theme.accent : theme.muted }}>{t[text]}</Label>
          </Pressable>
        );
      })}
    </View>
  );
}
