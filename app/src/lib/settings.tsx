import { useLocales } from 'expo-localization';
import { createContext, type PropsWithChildren, use, useCallback, useEffect, useMemo, useState } from 'react';
import { Platform } from 'react-native';

import { connectTo } from '@/api/client';
import { read, write } from './storage';
import { appLanguage, cardLanguage, type LanguageChoice, type Texts, texts } from './texts';

type Settings = {
  /** Null until the user gives the address. */
  server: string | null;
  setServer(address: string): Promise<void>;
  language: LanguageChoice;
  setLanguage(choice: LanguageChoice): Promise<void>;
  /** The language in which cards are first looked for. */
  cardLanguage: string;
  t: Texts;
};

const Context = createContext<Settings | null>(null);

export function useSettings(): Settings {
  const value = use(Context);
  if (!value) throw new Error('useSettings needs SettingsProvider');
  return value;
}
export const useTexts = (): Texts => useSettings().t;

const isChoice = (s: string | null): s is LanguageChoice => s === 'auto' || s === 'fr' || s === 'en';

export function SettingsProvider({ children }: PropsWithChildren) {
  const [device] = useLocales();
  const [kept, setKept] = useState<{ server: string | null; language: LanguageChoice } | null>(null);

  useEffect(() => {
    void (async () => {
      const [server, language] = await Promise.all([read('server'), read('language')]).catch(() => [null, null]);
      if (server) connectTo(server);
      setKept({ server, language: isChoice(language) ? language : 'auto' });
    })();
  }, []);

  const setServer = useCallback(async (server: string) => {
    await write('server', server);
    connectTo(server);
    setKept((k) => k && { ...k, server });
  }, []);
  const setLanguage = useCallback(async (language: LanguageChoice) => {
    setKept((k) => k && { ...k, language });
    await write('language', language);
  }, []);

  const shown = appLanguage(kept?.language ?? 'auto', device);
  useEffect(() => {
    if (Platform.OS === 'web') document.documentElement.lang = shown;
  }, [shown]);

  const value = useMemo(
    () => kept && { ...kept, setServer, setLanguage, cardLanguage: cardLanguage(kept.language, device), t: texts[shown] },
    [kept, setServer, setLanguage, device, shown],
  );
  return value && <Context value={value}>{children}</Context>;
}
