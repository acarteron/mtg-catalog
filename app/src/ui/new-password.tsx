import { type PropsWithChildren, useState } from 'react';
import { ScrollView, View } from 'react-native';

import { codeOf, type ErrorCode } from '@/api/client';
import { useSettings } from '@/lib/settings';
import { Button, Field, Label, Notice, styles } from './kit';

type Props = PropsWithChildren<{
  title: string;
  onSubmit: (password: string) => Promise<void>;
  /** What to say of an error, when there is better than its usual text. */
  explain?: (code: ErrorCode) => string | undefined;
}>;

/** A page to choose a new password. The children are the fields that prove who asks. */
export function NewPassword({ title, onSubmit, explain, children }: Props) {
  const { t } = useSettings();
  const [next, setNext] = useState('');
  const [again, setAgain] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    if (busy) return;
    const length = [...next].length;
    if (length < 10 || length > 200) return setError(t.passwordTooShort);
    if (next !== again) return setError(t.passwordsDiffer);
    setBusy(true);
    setError(null);
    try {
      await onSubmit(next);
    } catch (e) {
      const code = codeOf(e);
      setError(explain?.(code) ?? t.errors[code]);
    }
    setBusy(false);
  };

  const secret = { secureTextEntry: true, autoCapitalize: 'none', autoComplete: 'new-password', onSubmitEditing: submit } as const;
  return (
    <ScrollView keyboardShouldPersistTaps="handled">
      <View style={[styles.page, { maxWidth: 420, paddingTop: 32 }]}>
        <Label tone="title">{title}</Label>
        {error ? <Notice danger>{error}</Notice> : null}
        {children}
        <Field label={t.newPassword} hint={t.newPasswordHint} value={next} onChangeText={setNext} {...secret} />
        <Field label={t.newPasswordAgain} value={again} onChangeText={setAgain} {...secret} />
        <Button label={t.save} onPress={submit} busy={busy} />
      </View>
    </ScrollView>
  );
}
