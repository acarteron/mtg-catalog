# App (Expo)

Expo (React Native + TypeScript) client. The web version is in use; the Android version builds and runs.

## Status

Phases 4 to 6: server address, login, collection (list, filter, total value, offline copy), detail of a line, adding by photo (Android), by number or by name, decks (from a list or card by card, mana curve, warnings of the format, export), settings. In French and English. The Android version was tried on an emulator (Android 15), not on a real phone yet; iPhone and iPad only have the web version.

## Commands

- `npm ci`: install
- `npm test`: tests, on a fake API
- `npm run typecheck`
- `npm run api:types`: after a change of `server/openapi.yaml`, regenerate `src/api/schema.d.ts`
- `EXPO_PUBLIC_API_URL=http://127.0.0.1:8080 npm run web`: development server on port 8081. The variable only fills in the address asked at first. The API must allow it: `CORS_ORIGINS=http://localhost:8081` in `deploy/.env`.
- `npm run build:web`: static files in `dist/`. `deploy/docker-compose.yml` builds and serves them.

### Android

Needs the Android SDK (with its licenses accepted) and a JDK 17 or 21. Gradle downloads the NDK and the platforms it lacks. About 10 minutes the first time.

```sh
export JAVA_HOME=/usr/lib/jvm/java-21-openjdk ANDROID_HOME=$HOME/Android/Sdk
npx expo prebuild --platform android
cd android && ./gradlew app:assembleRelease -PreactNativeArchitectures=arm64-v8a -Dorg.gradle.jvmargs="-Xmx4g -XX:MaxMetaspaceSize=1g"
adb install -r app/build/outputs/apk/release/app-release.apk
```

- `android/` is generated from `app.json` and ignored by git: change `app.json`, never that folder.
- `x86_64` is the architecture of the emulator, `arm64-v8a` the one of phones.
- The file is signed with the public test key of React Native: fine for one's own phone, not for distribution. Changing the key later means uninstalling the app first; the collection stays on the server.

Add packages with `npx expo install NAME`, which picks the version that fits the SDK.

### Measuring the reading of cards

Reads every photo of a folder on a device, without the app, and logs the lines found:

```sh
cd android && ./gradlew :card-reader:assembleDebugAndroidTest
adb install -r -t ../modules/card-reader/android/build/outputs/apk/androidTest/debug/card-reader-debug-androidTest.apk
adb shell mkdir -p /data/local/tmp/cards && adb push PHOTOS/*.jpg /data/local/tmp/cards/
adb shell am instrument -w re.chasam.cardreader.test/androidx.test.runner.AndroidJUnitRunner
adb logcat -d -v raw -s CardReader:I
```

Then send the lines of a photo to `POST /api/cards/recognize`.

## Layout

- `src/app`: one file per screen (Expo Router)
- `src/api`: HTTP client typed from the OpenAPI contract, and the messages shown for its errors
- `src/lib`: logic without display: session, queries, local copy, formats
- `src/ui`: shared components
- `modules/card-reader`: reads the text of a photo on the device (Kotlin, ML Kit, Latin letters). `CardReader.kt` does not depend on Expo: the game will use it too.
- `*.web.ts`: the browser variant of the file beside it

## Choices

- `react-native-reanimated` and `react-native-worklets` are not used directly. They are listed to hold the versions of the SDK: left alone, npm takes newer ones that do not compile on Android.
- Pictures from Scryfall go through `src/lib/picture.ts`: the default name of Android's HTTP library is refused.
- An addition keeps its `Idempotency-Key` until its content changes, so trying again never counts twice.
- Every word shown is in `src/lib/texts.ts`. A new language is one more object there; the compiler lists what is missing.
- Cards keep the language they were added in, whatever the language of the app.
- The local copy holds the list and the value only. It is read at startup, replaced as soon as the server answers, and erased at logout.
