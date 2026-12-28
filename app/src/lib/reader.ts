import { requireOptionalNativeModule } from 'expo';
import { File, Paths } from 'expo-file-system';

export type Line = { text: string; top: number };

// modules/card-reader. Missing on iOS for now.
const reader = requireOptionalNativeModule<{ read(uri: string): Promise<Line[]> }>('CardReader');

/** Whether this device can read the text of a photo. */
export const canRead = reader !== null;

/** Reads the text of a photo on the device: the photo itself is sent nowhere, and its copy in the cache is erased. */
export async function readLines(uri: string): Promise<Line[]> {
  try {
    return await reader!.read(uri);
  } finally {
    if (uri.startsWith(Paths.cache.uri)) new File(uri).delete();
  }
}
