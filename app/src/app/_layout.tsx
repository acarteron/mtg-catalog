import { QueryClientProvider } from '@tanstack/react-query';
import { Stack } from 'expo-router';
import { StatusBar } from 'expo-status-bar';

import { queryClient } from '@/lib/queries';
import { SessionProvider, useSession } from '@/lib/session';
import { SettingsProvider, useSettings } from '@/lib/settings';
import { useTheme } from '@/ui/kit';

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
  if (!ready) return null;
  return (
    <>
      <StatusBar style="auto" />
      <Stack
        screenOptions={{
          headerStyle: { backgroundColor: theme.surface },
          headerTintColor: theme.text,
          contentStyle: { backgroundColor: theme.background },
        }}>
        <Stack.Protected guard={!!server && !!session}>
          <Stack.Screen name="index" options={{ title: t.collection }} />
          <Stack.Screen name="add" options={{ title: t.addCard }} />
          <Stack.Screen name="card/[id]" options={{ title: t.detail }} />
        </Stack.Protected>
        <Stack.Protected guard={!!server && !session}>
          <Stack.Screen name="login" options={{ title: t.login }} />
        </Stack.Protected>
        <Stack.Protected guard={!!server}>
          <Stack.Screen name="settings" options={{ title: t.settings }} />
        </Stack.Protected>
        <Stack.Protected guard={!server}>
          <Stack.Screen name="server" options={{ title: t.server }} />
        </Stack.Protected>
      </Stack>
    </>
  );
}
