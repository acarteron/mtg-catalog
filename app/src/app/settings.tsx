import { router } from 'expo-router';
import { useEffect, useRef } from 'react';
import { ScrollView, View } from 'react-native';

import { useSession } from '@/lib/session';
import { useSettings } from '@/lib/settings';
import { languageNames, type LanguageChoice } from '@/lib/texts';
import { Button, Choice, Label, styles } from '@/ui/kit';
import { ServerForm } from '@/ui/server-form';

export default function Settings() {
  const { t, server, setServer, language, setLanguage } = useSettings();
  const { session, signOut } = useSession();
  // This screen outlives the session: once logged out, there is nothing left under it to go back to.
  const wasIn = useRef(false);
  useEffect(() => {
    if (wasIn.current && !session) router.replace('/login');
    wasIn.current = !!session;
  }, [session]);

  const languages: { value: LanguageChoice; label: string }[] = [
    { value: 'auto', label: t.deviceLanguage },
    { value: 'fr', label: languageNames.fr },
    { value: 'en', label: languageNames.en },
  ];
  return (
    <ScrollView keyboardShouldPersistTaps="handled">
      <View style={styles.page}>
        <Choice label={t.appLanguage} value={language} options={languages} onChange={(l) => void setLanguage(l)} />
        <ServerForm
          initial={server ?? ''}
          action={t.changeServer}
          hint={session ? t.changeServerHint : undefined}
          onAccepted={async (address) => {
            // First: the token must not go to another server.
            await signOut();
            await setServer(address);
          }}
        />
        {session ? (
          <View style={{ gap: 8, alignItems: 'flex-start' }}>
            <Label tone="strong">{t.account}</Label>
            <Label>{session.email}</Label>
            <Button label={t.changePassword} kind="plain" onPress={() => router.push('/password')} />
            <Button label={t.logOut} kind="plain" onPress={() => void signOut()} />
          </View>
        ) : null}
      </View>
    </ScrollView>
  );
}
