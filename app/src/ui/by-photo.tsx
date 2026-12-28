import { CameraView, useCameraPermissions } from 'expo-camera';
import { launchImageLibraryAsync } from 'expo-image-picker';
import { useRef, useState } from 'react';
import { StyleSheet, View } from 'react-native';

import { api, type Card, codeOf, type ErrorCode, type Recognition } from '@/api/client';
import { readLines } from '@/lib/reader';
import { useTexts } from '@/lib/settings';
import { Button, Label, Notice, styles } from './kit';

type Props = {
  lang: string;
  /** One card. `asked` is the language read on it. */
  onFound: (card: Card, asked: string, sure: boolean) => void;
  /** Several editions, or nothing. */
  onUnsure: (r: Recognition | null) => void;
};

/** Takes a photo of a card, reads it on the device and asks the server which card it is. */
export function ByPhoto({ lang, onFound, onUnsure }: Props) {
  const t = useTexts();
  const [permission, ask] = useCameraPermissions();
  const camera = useRef<CameraView>(null);
  const [ready, setReady] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorCode | 'photo' | null>(null);

  const recognize = async (take: () => Promise<string | null>) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const lines = await take()
        .then((uri) => (uri === null ? null : readLines(uri)))
        .catch(() => setError('photo'));
      if (!lines) return;
      // The limits of the server.
      const r = lines.length
        ? await api.recognize(lines.slice(0, 200).map((l) => ({ text: l.text.slice(0, 250), top: l.top })), lang)
        : null;
      if (r?.candidates.length === 1) onFound(r.candidates[0], r.read.lang || r.candidates[0].lang, r.matched_by !== 'number');
      else onUnsure(r);
    } catch (e) {
      setError(codeOf(e));
    } finally {
      setBusy(false);
    }
  };
  const shoot = () => recognize(async () => (await camera.current!.takePictureAsync({ quality: 0.9 })).uri);
  const pick = () =>
    recognize(async () => {
      const chosen = await launchImageLibraryAsync({ mediaTypes: ['images'] });
      return chosen.canceled ? null : chosen.assets[0].uri;
    });

  return (
    <>
      {permission?.granted ? (
        <>
          <View style={own.frame}>
            <CameraView ref={camera} style={StyleSheet.absoluteFill} ratio="4:3" autofocus="off" onCameraReady={() => setReady(true)} />
            <View pointerEvents="none" style={own.guide} />
          </View>
          <Label tone="muted">{t.photoHint}</Label>
        </>
      ) : permission ? (
        <Notice>{permission.canAskAgain ? t.cameraWhy : t.cameraRefused}</Notice>
      ) : null}
      {error ? <Notice danger>{error === 'photo' ? t.photoUnread : t.errors[error]}</Notice> : null}
      <View style={styles.line}>
        {permission?.granted ? <Button label={t.shoot} onPress={shoot} busy={busy || !ready} /> : null}
        {permission && !permission.granted && permission.canAskAgain ? <Button label={t.allowCamera} onPress={ask} /> : null}
        <Button label={t.pickPhoto} kind="plain" onPress={pick} busy={busy} />
      </View>
    </>
  );
}

const own = StyleSheet.create({
  // The proportions of the photo: what is seen is what is read.
  frame: { width: '100%', maxWidth: 480, aspectRatio: 3 / 4, borderRadius: 12, overflow: 'hidden', backgroundColor: '#000' },
  // A card is 63 by 88 mm.
  guide: {
    position: 'absolute', top: '4%', height: '92%', aspectRatio: 63 / 88, alignSelf: 'center',
    borderWidth: 2, borderColor: '#ffffffcc', borderRadius: 14,
  },
});
