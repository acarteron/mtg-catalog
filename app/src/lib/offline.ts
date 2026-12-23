import { File, Paths } from 'expo-file-system';

// The local copy of the collection, on phones. See offline.web.ts for browsers.
const file = () => new File(Paths.document, 'collection.json');

export async function readCopy(): Promise<string | null> {
  return file().exists ? file().text() : null;
}

export async function writeCopy(text: string): Promise<void> {
  await file().write(text);
}

export async function deleteCopy(): Promise<void> {
  if (file().exists) await file().delete();
}
