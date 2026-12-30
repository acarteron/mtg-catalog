import { useState } from 'react';

import { useSession } from '@/lib/session';
import { useSettings } from '@/lib/settings';
import { Field, Label } from '@/ui/kit';
import { NewPassword } from '@/ui/new-password';

/** For a forgotten password. The server sends no mail: its administrator gives the code. */
export default function Reset() {
  const { t } = useSettings();
  const { reset } = useSession();
  const [email, setEmail] = useState('');
  const [code, setCode] = useState('');
  return (
    <NewPassword title={t.resetTitle} onSubmit={(password) => reset(email, code, password)}>
      <Label>{t.resetIntro}</Label>
      <Label tone="muted" selectable>{t.resetAdmin}</Label>
      <Field label={t.email} value={email} onChangeText={setEmail} inputMode="email" autoCapitalize="none" autoComplete="email" />
      <Field label={t.resetCode} value={code} onChangeText={setCode} autoCapitalize="characters" autoComplete="one-time-code" />
    </NewPassword>
  );
}
