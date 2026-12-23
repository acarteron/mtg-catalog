// Native modules, replaced by memory.
jest.mock('expo-secure-store', () => {
  const kept = new Map<string, string>();
  return {
    getItemAsync: async (k: string) => kept.get(k) ?? null,
    setItemAsync: async (k: string, v: string) => void kept.set(k, v),
    deleteItemAsync: async (k: string) => void kept.delete(k),
  };
});
// A phone set to French, unless a test says otherwise.
jest.mock('expo-localization', () => {
  const device = { languageCode: 'fr', languageScriptCode: null };
  return { device, useLocales: () => [device] };
});
jest.mock('expo-crypto', () => ({
  getRandomBytes: (n: number) => new Uint8Array(jest.requireActual('crypto').randomBytes(n)),
}));
jest.mock('@/lib/offline', () => {
  const kept = new Map<string, string>();
  return {
    readCopy: async () => kept.get('copy') ?? null,
    writeCopy: async (v: string) => void kept.set('copy', v),
    deleteCopy: async () => void kept.delete('copy'),
  };
});
