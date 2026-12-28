import { fireEvent, screen } from '@testing-library/react-native';
import * as SecureStore from 'expo-secure-store';

import { deleteCopy } from '@/lib/offline';
import { queryClient } from '@/lib/queries';
import { texts } from '@/lib/texts';
import { card, item } from '@/testing/fixtures';
import { open } from '@/testing/open';
import { failure, fakeServer } from '@/testing/server';

const mockRead = jest.fn();
const mockPick = jest.fn();
const mockShoot = jest.fn();
let mockPermission: { granted: boolean; canAskAgain: boolean } | null;
const mockAsk = jest.fn();

jest.mock('@/lib/reader', () => ({ canRead: true, readLines: (uri: string) => mockRead(uri) }));
jest.mock('expo-image-picker', () => ({ launchImageLibraryAsync: () => mockPick() }));
jest.mock('expo-camera', () => {
  const { useImperativeHandle, useEffect } = jest.requireActual('react');
  return {
    useCameraPermissions: () => [mockPermission, mockAsk],
    CameraView: ({ ref, onCameraReady }: any) => {
      useImperativeHandle(ref, () => ({ takePictureAsync: () => mockShoot() }));
      useEffect(() => onCameraReady(), []);
      return null;
    },
  };
});

const press = (name: string | RegExp) => fireEvent.press(screen.getByRole('button', { name }));
const recognized = (matched_by: string, candidates = [card({})], read = { set: '2x2', collector_number: '117', lang: 'fr' }) => () => ({
  status: 200, body: { matched_by, read, candidates },
});
const text = [{ text: 'Foudre', top: 10 }, { text: '2X2 • FR', top: 900 }];

beforeEach(async () => {
  await SecureStore.setItemAsync('server', 'http://api.test');
  await SecureStore.setItemAsync('session', JSON.stringify({ token: 'token-1', email: 'a@example.com' }));
  queryClient.clear();
  await deleteCopy();
  mockPermission = { granted: true, canAskAgain: true };
  mockAsk.mockReset();
  mockShoot.mockReset().mockResolvedValue({ uri: 'file:///photo.jpg' });
  mockRead.mockReset().mockResolvedValue(text);
  mockPick.mockReset();
});
afterAll(() => queryClient.clear());

const start = async () => {
  const server = fakeServer();
  await open('/add');
  await screen.findByRole('button', { name: 'Photographier la carte' });
  return server;
};

test('a photo leads to the card, which is added only once confirmed', async () => {
  const server = await start();
  server.routes['POST /api/cards/recognize'] = recognized('number_and_name');
  server.routes['POST /api/collection'] = () => ({ status: 200, body: item({}) });
  await press('Photographier la carte');
  expect(await screen.findByText('Double Masters 2022 (2X2) n° 117')).toBeTruthy();
  expect(mockRead).toHaveBeenCalledWith('file:///photo.jpg');
  expect(server.sent('POST /api/cards/recognize')[0].body).toEqual({ lines: text, lang: 'fr' });
  expect(server.sent('POST /api/collection')).toHaveLength(0);
  await press('Ajouter à ma collection');
  expect(await screen.findByText(/Ajouté : 1/)).toBeTruthy();
  // Ready for the next card.
  expect(screen.getByRole('button', { name: 'Photographier la carte' })).toBeTruthy();
});

test('a card found without its name being read asks to check', async () => {
  const server = await start();
  server.routes['POST /api/cards/recognize'] = recognized('number');
  await press('Photographier la carte');
  expect(await screen.findByText(/Le nom n'a pas pu être vérifié/)).toBeTruthy();
});

test('several editions are proposed', async () => {
  const server = await start();
  const second = card({ scryfall_id: 'm10', set: 'm10', set_name: 'Magic 2010', collector_number: '146' });
  server.routes['POST /api/cards/recognize'] = recognized('name', [card({}), second], { set: '', collector_number: '', lang: '' });
  await press('Photographier la carte');
  await fireEvent.press(await screen.findByRole('button', { name: /Magic 2010/ }));
  expect(await screen.findByText('Magic 2010 (M10) n° 146')).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Ajouter à ma collection' })).toBeTruthy();
});

test('nothing found: what was read is ready in the form by number', async () => {
  const server = await start();
  server.routes['POST /api/cards/recognize'] = recognized('none', [], { set: 'abc', collector_number: '12', lang: '' });
  await press('Photographier la carte');
  expect(await screen.findByText(/Carte non reconnue/)).toBeTruthy();
  await press('Par numéro');
  expect(screen.getByLabelText('Édition').props.value).toBe('ABC');
  expect(screen.getByLabelText('Numéro').props.value).toBe('12');
});

test('no text on the photo: the server is not asked', async () => {
  const server = await start();
  mockRead.mockResolvedValue([]);
  await press('Photographier la carte');
  expect(await screen.findByText(/Carte non reconnue/)).toBeTruthy();
  expect(server.sent('POST /api/cards/recognize')).toHaveLength(0);
});

test('a failure is said, and the camera stays', async () => {
  const server = await start();
  server.routes['POST /api/cards/recognize'] = () => failure(500, 'internal');
  await press('Photographier la carte');
  expect(await screen.findByText(texts.fr.errors.internal)).toBeTruthy();
  mockShoot.mockRejectedValue(new Error('busy'));
  await press('Photographier la carte');
  expect(await screen.findByText(/La photo n'a pas pu être lue/)).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Photographier la carte' })).toBeTruthy();
});

test('a photo already taken can be used', async () => {
  const server = await start();
  server.routes['POST /api/cards/recognize'] = recognized('number_and_name');
  mockPick.mockResolvedValueOnce({ canceled: true, assets: null });
  await press('Choisir une photo');
  expect(mockRead).not.toHaveBeenCalled();
  mockPick.mockResolvedValueOnce({ canceled: false, assets: [{ uri: 'file:///old.jpg' }] });
  await press('Choisir une photo');
  expect(await screen.findByRole('button', { name: 'Ajouter à ma collection' })).toBeTruthy();
  expect(mockRead).toHaveBeenCalledWith('file:///old.jpg');
});

test('the camera is asked for, and a refusal leaves the other ways', async () => {
  mockPermission = { granted: false, canAskAgain: true };
  fakeServer();
  await open('/add');
  await fireEvent.press(await screen.findByRole('button', { name: "Autoriser l'appareil photo" }));
  expect(mockAsk).toHaveBeenCalled();
  expect(screen.queryByRole('button', { name: 'Photographier la carte' })).toBeNull();
  expect(screen.getByRole('button', { name: 'Choisir une photo' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Par numéro' })).toBeTruthy();
});
