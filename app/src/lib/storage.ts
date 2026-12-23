import * as SecureStore from 'expo-secure-store';

// The token and the settings, in the keychain of the phone. See storage.web.ts for browsers.
export const read = (key: string): Promise<string | null> => SecureStore.getItemAsync(key);
export const write = (key: string, value: string): Promise<void> => SecureStore.setItemAsync(key, value);
export const erase = (key: string): Promise<void> => SecureStore.deleteItemAsync(key);
