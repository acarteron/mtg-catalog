import { type PropsWithChildren, useId } from 'react';
import {
  ActivityIndicator, Image, Pressable, StyleSheet, Text, TextInput, type TextInputProps, type TextProps, useColorScheme, View,
} from 'react-native';

import { picture } from '@/lib/picture';

const light = {
  background: '#f6f5f2', surface: '#ffffff', border: '#d9d6cf', control: '#85807a', text: '#1c1b19', muted: '#66625a',
  accent: '#7a3e12', onAccent: '#ffffff', selected: '#f3e4d8', danger: '#a4231c', info: '#ece9e2',
};
const dark: typeof light = {
  background: '#161513', surface: '#22201d', border: '#3b3833', control: '#8a857c', text: '#f1eee8', muted: '#aaa59b',
  accent: '#e8a878', onAccent: '#24140a', selected: '#46301f', danger: '#ff9a90', info: '#2c2925',
};
/** `control` is the edge of what can be typed in or chosen, `border` only decorates. */
export const palettes = { light, dark };
export const useTheme = () => (useColorScheme() === 'dark' ? dark : light);

type Tone = 'title' | 'strong' | 'body' | 'muted' | 'danger';

export function Label({ tone = 'body', style, ...rest }: TextProps & { tone?: Tone }) {
  const t = useTheme();
  const color = tone === 'muted' ? t.muted : tone === 'danger' ? t.danger : t.text;
  return <Text role={tone === 'title' ? 'heading' : undefined} {...rest} style={[{ color }, styles[tone], style]} />;
}

export function Field({ label, hint, multiline, style, ...rest }: TextInputProps & { label: string; hint?: string }) {
  const t = useTheme();
  const id = useId();
  return (
    <View style={styles.field}>
      <Label tone="strong">{label}</Label>
      <TextInput
        accessibilityLabel={label}
        accessibilityHint={hint}
        // Browsers only: they ignore the hint above.
        {...(hint ? { 'aria-describedby': id } : null)}
        multiline={multiline}
        placeholderTextColor={t.muted}
        autoCorrect={false}
        {...rest}
        style={[styles.input, multiline && styles.long, { color: t.text, backgroundColor: t.surface, borderColor: t.control }, style]}
      />
      {hint ? <Label id={id} tone="muted">{hint}</Label> : null}
    </View>
  );
}

type ButtonProps = { label: string; /** Said by screen readers, when the label is a sign. */ name?: string; onPress: () => void; busy?: boolean; kind?: 'main' | 'plain' | 'danger' };

export function Button({ label, name = label, onPress, busy = false, kind = 'main' }: ButtonProps) {
  const t = useTheme();
  const main = kind === 'main';
  const color = main ? t.onAccent : kind === 'danger' ? t.danger : t.accent;
  return (
    <Pressable
      role="button"
      accessibilityLabel={name}
      accessibilityState={{ disabled: busy, busy }}
      disabled={busy}
      onPress={onPress}
      style={({ pressed }) => [
        styles.button,
        { backgroundColor: main ? t.accent : 'transparent', borderColor: main ? t.accent : color, opacity: pressed || busy ? 0.6 : 1 },
      ]}>
      {busy ? <ActivityIndicator color={color} /> : <Text style={[styles.buttonText, { color }]}>{label}</Text>}
    </Pressable>
  );
}

type ChoiceProps<T extends string> = {
  label: string; value: T; options: { value: T; label: string }[]; onChange: (v: T) => void;
};

export const optionsOf = <T extends string>(labels: Record<T, string>) =>
  (Object.keys(labels) as T[]).map((value) => ({ value, label: labels[value] }));

export function Choice<T extends string>({ label, value, options, onChange }: ChoiceProps<T>) {
  const t = useTheme();
  return (
    <View style={styles.field} role="group" aria-label={label}>
      <Label tone="strong">{label}</Label>
      <View style={styles.chips}>
        {options.map((o) => {
          const selected = o.value === value;
          return (
            <Pressable
              key={o.value}
              role="button"
              accessibilityLabel={o.label}
              aria-pressed={selected}
              accessibilityState={{ selected }}
              onPress={() => onChange(o.value)}
              style={[styles.chip, { backgroundColor: selected ? t.selected : t.surface, borderColor: selected ? t.accent : t.control }]}>
              <Label style={selected && styles.strong}>{o.label}</Label>
            </Pressable>
          );
        })}
      </View>
    </View>
  );
}

export function Notice({ children, danger = false }: PropsWithChildren<{ danger?: boolean }>) {
  const t = useTheme();
  return (
    <View role={danger ? 'alert' : 'status'} aria-live={danger ? 'assertive' : 'polite'} style={[styles.notice, { backgroundColor: t.info, borderColor: danger ? t.danger : t.border }]}>
      <Label tone={danger ? 'danger' : 'body'}>{children}</Label>
    </View>
  );
}

export function CardImage({ uri, width, name }: { uri: string | null | undefined; width: number; name: string }) {
  const t = useTheme();
  const size = { width, height: Math.round(width * 1.395), borderRadius: width * 0.05 };
  if (!uri) {
    return (
      <View style={[size, styles.noImage, { backgroundColor: t.info }]}>
        <Label tone="muted">?</Label>
      </View>
    );
  }
  return <Image source={picture(uri)} accessibilityLabel={name} style={[size, { backgroundColor: t.info }]} />;
}

export const styles = StyleSheet.create({
  title: { fontSize: 22, fontWeight: '700' },
  strong: { fontSize: 15, fontWeight: '600' },
  body: { fontSize: 15 },
  muted: { fontSize: 14 },
  danger: { fontSize: 15 },
  page: { width: '100%', maxWidth: 860, alignSelf: 'center', padding: 16, gap: 16 },
  field: { gap: 6 },
  input: { borderWidth: 1, borderRadius: 8, paddingHorizontal: 12, minHeight: 44, fontSize: 16 },
  long: { minHeight: 160, paddingVertical: 10, textAlignVertical: 'top' },
  button: { minHeight: 44, paddingHorizontal: 18, borderRadius: 8, borderWidth: 1, alignItems: 'center', justifyContent: 'center' },
  buttonText: { fontSize: 16, fontWeight: '600' },
  chips: { flexDirection: 'row', flexWrap: 'wrap', gap: 8 },
  chip: { minHeight: 44, justifyContent: 'center', paddingHorizontal: 12, borderRadius: 22, borderWidth: 1 },
  notice: { borderWidth: 1, borderRadius: 8, padding: 12 },
  noImage: { alignItems: 'center', justifyContent: 'center' },
  line: { flexDirection: 'row', flexWrap: 'wrap', gap: 12, alignItems: 'center' },
  grow: { flex: 1, minWidth: 0 },
  row: { flexDirection: 'row', gap: 12, alignItems: 'center', padding: 10, borderWidth: 1, borderRadius: 10 },
});
