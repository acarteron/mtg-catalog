# Game (Unity)

The game table for PC and tablets: animated cards, decks, and a WebSocket to the server. Unity 6000.3 LTS.

## Status

Written and compiled against the reference assemblies of Unity, **never run in Unity yet**. Everything in `Assets/Core` is tested. Expect display fixes at the first run. Scanning cards in the game is not written.

## First run

1. Install Unity 6000.7.1f1 with Unity Hub (add Android Build Support for a tablet).
2. `./plugins.sh`: fetches the Protobuf libraries, which are not committed.
3. Open this folder in Unity Hub, open or create any scene, press Play: the code makes everything.
4. Log in with the address of the server and an account that has a deck.
5. Create a game, then give its code to the scripted opponent, which needs a second account:

```sh
docker compose -f ../deploy/docker-compose.yml exec api /api user add opponent@example.com
cd ../server && PASSWORD=... go run ./cmd/opponent -url https://localhost -email opponent@example.com -code CODE
```

The local certificate of Caddy is unknown to the opponent and maybe to Unity. On the machine of the server, use `http://localhost:8080` for both.

"Smoothness test" on the first screen moves 100 cards and shows the frames per second: run it on the tablet first.

If the mouse does nothing: Project Settings > Player > Active Input Handling must be "Input Manager (Old)" or "Both".

After the first opening, commit what Unity adds: the `.meta` files, `Packages/packages-lock.json` and `ProjectSettings`.

## Playing

Touch a card for its actions, touch it twice to tap it, or drag it: battlefield, hand, or a pile on the right. Touch your library to draw, search or shuffle, and a graveyard or an exile to open it. "More" has the messages, dice, tokens and concede. The server does not check the rules of Magic: the players do.

Against the Horde, choose the number of players when creating the game; alone, it starts at once. The library of the Horde is its life: it counts your unblocked attackers itself in the damage step, and touching its library removes cards by hand. Press "Pass" to let it go on. You move its dead creatures yourself. With partners, "See" shows another side of the table.

## Code

- `Assets/Core`: plain C# without Unity. State that follows the events, connection that repairs itself, HTTP client, where each card goes, actions, texts in both languages.
- `Assets/Table`: the screens. No scene or prefab.
- `Assets/Editor`: builds, from the menu "MTG" or `-executeMethod Mtg.Editor.Build.Linux` (`Windows`, `Android`).
- The back of the cards is a drawing of our own.
- The login token is kept in the preferences of the app, unencrypted.

## Tests

Without Unity, with .NET 11:

```sh
dotnet test Tests/Tests    # logic
dotnet build Tests/Table   # the screens compile
```

With `LIVE_URL` (a test server with the accounts `bot1@example.com` and `bot2@example.com`, and at least one deck for the second) and `PASSWORD`, one more test plays a real game through the network.
