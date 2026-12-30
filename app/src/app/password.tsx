import { useState } from 'react';
import { ScrollView, View } from 'react-native';

import { api } from '@/api/client';
import { useSession } from '@/lib/session';
import { useSettings } from '@/lib/settings';
import { Field, Notice, styles } from '@/ui/kit';
import { NewPassword } from '@/ui/new-password';

export default function Password() {
  const { t } = useSettings();
  const { session } = useSession();
  const [current, setCurrent] = useState('');
  const [done, setDone] = useState(false);
  if (done) {
    return (
      <ScrollView>
        <View style={styles.page}>
          <Notice>{t.passwordChanged}</Notice>
        </View>
      </ScrollView>
    );
  }
  return (
    <NewPassword
      title={t.changePassword}
      explain={(code) => (code === 'invalid_credentials' ? t.wrongCurrent : undefined)}
      onSubmit={async (password) => {
        await api.changePassword(session?.email ?? '', current, password);
        setDone(true);
      }}>
      <Field label={t.currentPassword} value={current} onChangeText={setCurrent} secureTextEntry autoCapitalize="none" autoComplete="current-password" />
    </NewPassword>
  );
}
