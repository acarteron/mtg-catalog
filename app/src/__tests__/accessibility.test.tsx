import { render, screen } from '@testing-library/react-native';
import { StyleSheet } from 'react-native';

import { SettingsProvider } from '@/lib/settings';
import { CardText } from '@/ui/card-text';
import { Choice, Field, Label, Notice, palettes, styles } from '@/ui/kit';

const channel = (v: number) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const light = (hex: string) =>
  [1, 3, 5].map((i) => channel(parseInt(hex.slice(i, i + 2), 16) / 255)).reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0);
const contrast = (a: string, b: string) => {
  const [low, high] = [light(a), light(b)].sort((x, y) => x - y);
  return (high + 0.05) / (low + 0.05);
};

describe.each(Object.entries(palettes))('colors, %s', (_, p) => {
  test('texts can be read on every background', () => {
    for (const text of [p.text, p.muted, p.accent, p.danger])
      for (const under of [p.background, p.surface, p.selected, p.info]) expect(contrast(text, under)).toBeGreaterThanOrEqual(4.5);
    expect(contrast(p.onAccent, p.accent)).toBeGreaterThanOrEqual(4.5);
  });
  test('the edge of a field or a choice can be seen', () => {
    for (const under of [p.background, p.surface]) expect(contrast(p.control, under)).toBeGreaterThanOrEqual(3);
  });
});

test('fingers have 44 points', () => {
  for (const s of [styles.input, styles.button, styles.chip]) expect(s.minHeight).toBeGreaterThanOrEqual(44);
});

test('a card text is read as one sentence, symbols in words', async () => {
  await render(<SettingsProvider><CardText>{'{T}: Add {G}.'}</CardText></SettingsProvider>);
  expect(await screen.findByLabelText(/^(engager : Add vert\.|engager: Add vert\.|tap: Add green\.)$/)).toBeTruthy();
  // Once, not once more for each picture.
  expect(screen.queryByLabelText(/^(vert|green)$/)).toBeNull();
});

test('messages are said when they appear', async () => {
  await render(<><Notice>Fine</Notice><Notice danger>Wrong</Notice></>);
  const live = (text: string) => screen.getByText(text).parent?.props.accessibilityLiveRegion ?? screen.getByText(text).parent?.props['aria-live'];
  expect(live('Fine')).toBe('polite');
  expect(live('Wrong')).toBe('assertive');
});

test('a title is a heading', async () => {
  await render(<Label tone="title">Burn</Label>);
  expect(screen.getByRole('heading', { name: 'Burn' })).toBeTruthy();
});

test('a field says its hint, and keeps the room asked for a list', async () => {
  await render(<><Field label="Set" hint="Three letters" /><Field label="List" multiline /></>);
  expect(screen.getByLabelText('Set').props.accessibilityHint).toBe('Three letters');
  expect(StyleSheet.flatten(screen.getByLabelText('List').props.style).minHeight).toBeGreaterThanOrEqual(160);
});

test('a choice says which one is selected', async () => {
  await render(<Choice label="Format" value="a" options={[{ value: 'a', label: 'A' }, { value: 'b', label: 'B' }]} onChange={() => {}} />);
  expect(screen.getByRole('button', { name: 'A', selected: true })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'B', selected: false })).toBeTruthy();
});
