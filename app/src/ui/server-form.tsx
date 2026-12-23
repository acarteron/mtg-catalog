import { useState } from 'react';
import { Platform } from 'react-native';

import { probe } from '@/api/client';
import { cleanServer } from '@/lib/input';
import { useSettings } from '@/lib/settings';
import { Button, Field, Notice } from './kit';

type Props = { initial: string; action: string; hint?: string; onAccepted: (address: string) => Promise<void> };

const local = /^http:\/\/(localhost|127\.0\.0\.1)(:|$)/;

/** Asks for the address of a server, and accepts it only once that server has answered. */
export function ServerForm({ initial, action, hint, onAccepted }: Props) {
  const { t, server } = useSettings();
  const [address, setAddress] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const submit = async () => {
    if (busy) return;
    const clean = cleanServer(address);
    if (!clean) return setError(t.serverErrors.invalid);
    if (clean === server) return setError(t.sameServer);
    setError('');
    setBusy(true);
    const found = await probe(clean);
    if (found === 'ok') {
      await onAccepted(clean);
    } else {
      const blocked = Platform.OS === 'web' && window.location.protocol === 'https:' && clean.startsWith('http:') && !local.test(clean);
      setError(t.serverErrors[blocked ? 'mixed' : found]);
    }
    setBusy(false);
  };

  return (
    <>
      <Field label={t.server} value={address} onChangeText={setAddress} inputMode="url" autoCapitalize="none" hint={t.serverHint} onSubmitEditing={submit} />
      {error ? <Notice danger>{error}</Notice> : null}
      <Button label={action} onPress={submit} busy={busy} kind={hint ? 'plain' : 'main'} />
      {hint ? <Notice>{hint}</Notice> : null}
    </>
  );
}
