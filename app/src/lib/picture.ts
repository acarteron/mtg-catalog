import { Platform } from 'react-native';

// Scryfall answers 400 to the default name of Android's HTTP library, and asks applications to give their own.
const headers = { 'User-Agent': 'mtg-catalog/1.0' };

/** The source of a picture kept at Scryfall. Browsers do not let a page choose this name. */
export const picture = (uri: string): { uri: string; headers?: Record<string, string> } =>
  Platform.OS === 'web' ? { uri } : { uri, headers };
