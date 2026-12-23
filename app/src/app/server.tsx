import { Platform, ScrollView, View } from 'react-native';

import { useSettings } from '@/lib/settings';
import { Label, styles } from '@/ui/kit';
import { ServerForm } from '@/ui/server-form';

// The web app usually comes from the server itself.
const guess = process.env.EXPO_PUBLIC_API_URL ?? (Platform.OS === 'web' ? globalThis.location?.origin : '') ?? '';

export default function Server() {
  const { t, setServer } = useSettings();
  return (
    <ScrollView keyboardShouldPersistTaps="handled">
      <View style={[styles.page, { maxWidth: 420, paddingTop: 48 }]}>
        <Label tone="title">{t.serverTitle}</Label>
        <Label>{t.serverIntro}</Label>
        <ServerForm initial={guess} action={t.useServer} onAccepted={setServer} />
      </View>
    </ScrollView>
  );
}
