import { router } from 'expo-router';
import { useState } from 'react';
import { ScrollView, View } from 'react-native';

import { codeOf, type ErrorCode } from '@/api/client';
import { useSettings } from '@/lib/settings';
import { useSession } from '@/lib/session';
import { Button, Field, Label, Notice, styles } from '@/ui/kit';

export default function Login() {
  const { signIn, expired } = useSession();
  const { server, t } = useSettings();
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorCode | null>(expired ? 'unauthorized' : null);

  const submit = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await signIn(email, password);
    } catch (e) {
      setError(codeOf(e));
      setBusy(false);
    }
  };

  return (
    <ScrollView keyboardShouldPersistTaps="handled">
      <View style={[styles.page, { maxWidth: 420, paddingTop: 48 }]}>
        <Label tone="title">{t.loginTitle}</Label>
        {error ? <Notice danger>{t.errors[error]}</Notice> : null}
        <Field label={t.email} value={email} onChangeText={setEmail} inputMode="email" autoCapitalize="none" autoComplete="email" onSubmitEditing={submit} />
        <Field label={t.password} value={password} onChangeText={setPassword} secureTextEntry autoCapitalize="none" autoComplete="current-password" onSubmitEditing={submit} />
        <Button label={t.logIn} onPress={submit} busy={busy} />
        <Button label={t.forgotten} kind="plain" onPress={() => router.push('/reset')} />
        <Label tone="muted">{server}</Label>
        <Button label={t.settings} kind="plain" onPress={() => router.push('/settings')} />
      </View>
    </ScrollView>
  );
}
