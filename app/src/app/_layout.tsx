import { QueryClientProvider } from '@tanstack/react-query';
import { router, Stack, useIsFocused } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { useEffect } from 'react';
import { Platform, Pressable, Text, View } from 'react-native';

import { queryClient } from '@/lib/queries';
import { SessionProvider, useSession } from '@/lib/session';
import { SettingsProvider, useSettings } from '@/lib/settings';
import { useWide } from '@/lib/view';
import { useTheme } from '@/ui/kit';
import { Menu } from '@/ui/menu';

// Under a screen opened by its address, so that one can go back.
export const unstable_settings = { anchor: 'index' };

export default function Layout() {
  return (
    <QueryClientProvider client={queryClient}>
      <SettingsProvider>
        <SessionProvider>
          <Screens />
        </SessionProvider>
      </SettingsProvider>
    </QueryClientProvider>
  );
}

function Screens() {
  const { ready, session } = useSession();
  const { server, t } = useSettings();
  const theme = useTheme();
  const wide = useWide();
  if (!ready) return null;
  const inside = !!server && !!session;
  return (
    <View role="main" style={{ flex: 1, backgroundColor: theme.background }}>
      <StatusBar style="auto" />
      <Stack
        screenOptions={{
          headerStyle: { backgroundColor: theme.surface },
          headerTintColor: theme.text,
          // In browsers the arrow of the library is too small for a finger, and is read in English.
          headerLeft: Platform.OS === 'web' ? ({ canGoBack }) => (canGoBack ? <Back /> : null) : undefined,
          headerTitle: Platform.OS === 'web' ? ({ children }) => <PageTitle>{children}</PageTitle> : undefined,
          headerRight: inside && wide ? () => <Menu place="header" /> : undefined,
          contentStyle: { backgroundColor: theme.background },
        }}>
        <Stack.Protected guard={!!server && !!session}>
          <Stack.Screen name="index" options={{ title: t.collection }} />
          <Stack.Screen name="add" options={{ title: t.addCard }} />
          <Stack.Screen name="decks" options={{ title: t.decks }} />
          <Stack.Screen name="new-deck" options={{ title: t.newDeck }} />
          <Stack.Screen name="build/[id]" options={{ title: t.build }} />
          <Stack.Screen name="deck/[id]" options={{ title: t.deck }} />
          <Stack.Screen name="card/[id]" options={{ title: t.detail }} />
          <Stack.Screen name="password" options={{ title: t.changePassword }} />
        </Stack.Protected>
        <Stack.Protected guard={!!server && !session}>
          <Stack.Screen name="login" options={{ title: t.login }} />
          <Stack.Screen name="reset" options={{ title: t.forgotten }} />
        </Stack.Protected>
        <Stack.Protected guard={!!server}>
          <Stack.Screen name="settings" options={{ title: t.settings }} />
        </Stack.Protected>
        <Stack.Protected guard={!server}>
          <Stack.Screen name="server" options={{ title: t.server }} />
        </Stack.Protected>
      </Stack>
      {inside && !wide ? <Menu place="bottom" /> : null}
    </View>
  );
}

/** In browsers the title is also that of the tab, for the history and for screen readers. */
function PageTitle({ children }: { children: string }) {
  const theme = useTheme();
  const focused = useIsFocused();
  useEffect(() => {
    if (focused) document.title = `${children} - MTG`;
  }, [focused, children]);
  return <Text role="heading" numberOfLines={1} style={{ color: theme.text, fontSize: 18, fontWeight: '500' }}>{children}</Text>;
}

function Back() {
  const { t } = useSettings();
  const theme = useTheme();
  return (
    <Pressable role="button" accessibilityLabel={t.goBack} onPress={() => router.back()} style={{ width: 44, height: 44, alignItems: 'center', justifyContent: 'center' }}>
      <Text style={{ color: theme.text, fontSize: 24 }}>←</Text>
    </Pressable>
  );
}
