using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Mtg.Core;
using UnityEngine;
using UnityEngine.UIElements;

namespace Mtg.Table
{
    public sealed class LoginScreen : Screen
    {
        public LoginScreen(App app) : base(app)
        {
            var page = Ui.Sheet(Root);
            page.contentContainer.style.maxWidth = 640;
            var server = Ui.Field(T["server"], app.Api.Url);
            var email = Ui.Field(T["email"], PlayerPrefs.GetString("email", ""));
            var password = Ui.Field(T["password"], "", secret: true);
            page.Add(Ui.Text(T["title"], 30));
            page.Add(server);
            page.Add(email);
            page.Add(password);
            Button login = null;
            void LogIn() => app.Run(async () =>
            {
                if (!Uri.TryCreate(server.value.Trim(), UriKind.Absolute, out var uri) || !uri.Scheme.StartsWith("http")) throw new ApiException("unreachable");
                login.SetEnabled(false);
                try
                {
                    app.SetServer(server.value.Trim());
                    await app.Api.Login(email.value.Trim(), password.value);
                    if (!app.IsShown(this)) return;
                    PlayerPrefs.SetString("email", email.value.Trim());
                    app.SaveSession();
                    app.Show(new HomeScreen(app));
                }
                finally { login.SetEnabled(true); }
            });
            login = Ui.Button(T["login"], LogIn, Ui.Accent);
            page.Add(Ui.Row(login,
                Ui.Button(T["demo"], () => app.Show(new DemoScreen(app))),
                Ui.Button(T["language"], () =>
                {
                    app.SetLanguage(T.Language == "fr" ? "en" : "fr");
                    app.Show(new LoginScreen(app));
                })));
        }
    }

    /// The games and the decks of the player.
    public sealed class HomeScreen : Screen
    {
        readonly VisualElement games = Ui.Column(), decks = Ui.Column(), start = Ui.Column();
        float nextRefresh;
        bool refreshing;
        // Kept until the game exists: asking again with it creates nothing more.
        string key = Guid.NewGuid().ToString();

        public HomeScreen(App app) : base(app)
        {
            var page = Ui.Sheet(Root);
            var top = Ui.Row(Ui.Grow(Ui.Text(T["title"], 30)), Ui.Button(T["refresh"], () => app.Run(Load)), Ui.Button(T["logout"], app.LogOut));
            page.Add(top);
            page.Add(start);
            page.Add(Ui.Text(T["games"], 24));
            page.Add(games);
            page.Add(Ui.Row(Ui.Grow(Ui.Text(T["decks"], 24)), Ui.Button(T["new_deck"], () => app.Run(async () =>
            {
                var d = await app.Api.CreateDeck(T["new_deck"], "casual", new List<DeckCard>(), Guid.NewGuid().ToString());
                if (app.IsShown(this)) app.Show(new DeckScreen(app, d));
            }))));
            page.Add(decks);
            games.Add(Ui.Text(T["loading"]));
            app.Run(Load);
        }

        /// The other player may join at any moment.
        public override void Update()
        {
            if (Time.unscaledTime < nextRefresh || refreshing) return;
            nextRefresh = Time.unscaledTime + 5;
            App.Run(LoadGames);
        }

        async Task Load()
        {
            nextRefresh = Time.unscaledTime + 5;
            var found = await App.Api.Decks();
            var profiles = await App.Api.Profiles();
            Ui.Clear(decks, found.Select(d => (VisualElement)Ui.Button($"{d.Name} ({d.Size})", () => App.Run(async () =>
            {
                var deck = await App.Api.Deck(d.Id);
                if (App.IsShown(this)) App.Show(new DeckScreen(App, deck));
            }))).ToArray());
            ShowStart(found, profiles);
            await LoadGames();
        }

        void ShowStart(List<DeckSummary> found, List<RulesProfile> profiles)
        {
            if (found.Count == 0)
            {
                Ui.Clear(start, Ui.Text(T["no_deck"]));
                return;
            }
            var name = Ui.Field(T["your_name"], PlayerPrefs.GetString("name", ""));
            name.maxLength = 30;
            var last = found.FindIndex(d => d.Id == PlayerPrefs.GetString("deck", ""));
            var deck = found[Math.Max(0, last)];
            var profile = profiles[0];
            var about = Ui.Text("", 16);
            void About() => about.text = string.Join("\n", profile.Notes.Select(n => T["note_" + n]).Prepend(T["mulligan_" + profile.Mulligan]));
            About();
            var code = Ui.Field(T["code"]);
            void Go(Func<Task<GameInfo>> how) => App.Run(async () =>
            {
                PlayerPrefs.SetString("name", name.value);
                PlayerPrefs.SetString("deck", deck.Id);
                var g = await how();
                key = Guid.NewGuid().ToString();
                if (!App.IsShown(this)) return;
                if (g.Status == "waiting") await LoadGames();
                else App.Show(new TableScreen(App, g));
            });
            // 0: against another player. Otherwise, the number of players against the horde.
            var horde = 0;
            Task<GameInfo> Create() => horde == 0
                ? App.Api.CreateGame(name.value.Trim(), deck.Id, profile.Id, key)
                : App.Api.CreateHorde(name.value.Trim(), deck.Id, profile.Id, horde, key);
            Ui.Clear(start, name,
                Ui.Choice(T["deck"], found, d => $"{d.Name} ({d.Size})", d => deck = d, Math.Max(0, last)),
                Ui.Choice(T["rules"], profiles, p => p.ReleasedAt == null ? p.Name : $"{p.Name} ({p.ReleasedAt.Substring(0, 4)})", p =>
                {
                    profile = p;
                    About();
                }),
                about,
                Ui.Choice(T["mode"], new List<int> { 0, 1, 2, 3 }, n => n == 0 ? T["mode_sandbox"] : T["mode_horde"].Replace("{n}", n.ToString()), n => horde = n),
                Ui.Row(Ui.Button(T["create"], () => Go(Create), Ui.Accent)),
                Ui.Row(Ui.Grow(code), Ui.Button(T["join"], () => Go(() => App.Api.JoinGame(code.value.Trim().ToUpperInvariant(), name.value.Trim(), deck.Id)), Ui.Accent)));
        }

        async Task LoadGames()
        {
            if (refreshing) return;
            refreshing = true;
            try
            {
                var found = await App.Api.Games();
                Ui.Clear(games, found.Select(Line).DefaultIfEmpty(Ui.Text(T["no_games"])).ToArray());
            }
            finally { refreshing = false; }
        }

        VisualElement Line(GameInfo g)
        {
            var who = string.Join(" / ", g.Players.Select(p => p.Name));
            var line = Ui.Paint(Ui.Row(Ui.Grow(Ui.Text($"{who}\n{T[g.Status].Replace("{code}", g.Code).Replace("{n}", (g.Size - g.Players.Count).ToString())}"))), Ui.Raised);
            line.style.marginBottom = 6;
            // Only its creator can remove it.
            if (g.Status == "waiting" && g.Seat != 1) return line;
            if (g.Status == "waiting")
                line.Add(Ui.Button(T["cancel"], () => App.Run(async () =>
                {
                    await App.Api.CancelGame(g.Id);
                    await LoadGames();
                }), Ui.Danger));
            else line.Add(Ui.Button(T["open"], () => App.Show(new TableScreen(App, g)), Ui.Accent));
            return line;
        }
    }
}
