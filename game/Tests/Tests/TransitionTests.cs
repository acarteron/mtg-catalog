using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Mtg.Core;
using Mtg.Protocol;
using Xunit;

namespace Mtg.Tests
{
    public class TransitionTests
    {
        static Event Moved(Motion motion) => new Event { Actor = motion.Owner, Happened = new Happened { Kind = Happened.Types.Kind.Move, Motions = { motion } } };

        [Fact]
        public void A_card_that_changes_zone_stays_the_same_card()
        {
            var t = Transition.Of(Golden.Server("event").Event, Golden.Model(true));
            Assert.Equal("o9", t.Same["o12"]);
        }

        [Fact]
        public void A_hidden_card_comes_from_its_zone_and_goes_to_it()
        {
            var m = Golden.Model(true);
            var played = Transition.Of(Moved(new Motion { Owner = 2, From = Zone.Library, To = Zone.Battlefield, ToId = 5 }), m);
            Assert.Equal(Layout.Pile(2, Zone.Library, false).X, played.From["o5"].X);
            var drawn = Transition.Of(Moved(new Motion { Owner = 2, From = Zone.Library, To = Zone.Hand }), m);
            Assert.Equal(Zone.Library, drawn.From["h2-2"].Zone);
            var hidden = Transition.Of(Moved(new Motion { Owner = 2, From = Zone.Battlefield, To = Zone.Hand, FromId = 77 }), m);
            Assert.True(hidden.To["o77"].Z > 4);
        }

        [Fact]
        public void The_card_under_the_finger_is_the_one_above()
        {
            var places = new List<Spot>
            {
                new Spot { Id = 1, X = 0, Z = 0, Scale = 1, Order = 1 },
                new Spot { Id = 2, X = 0.3f, Z = 0, Scale = 1, Order = 2 },
                new Spot { Id = 3, X = 5, Z = 0, Scale = 1, Order = 3, Tapped = true },
            };
            uint? At(float x, float z) => Layout.At(places, x, z)?.Id;
            Assert.Equal(2u, At(0.2f, 0));
            Assert.Equal(1u, At(-0.4f, 0));
            Assert.Equal(3u, At(5.65f, 0));
            Assert.Null(At(5, 0.65f));
        }
    }

    /// Needs a server: LIVE_URL, with the accounts bot1@example.com and bot2@example.com, password PASSWORD.
    sealed class LiveFactAttribute : FactAttribute
    {
        public LiveFactAttribute() { if (Environment.GetEnvironmentVariable("LIVE_URL") == null) Skip = "set LIVE_URL to run it"; }
    }

    public class LiveTests
    {
        static async Task<ServerApi> Login(string who)
        {
            var api = new ServerApi(Environment.GetEnvironmentVariable("LIVE_URL"));
            await api.Login(who + "@example.com", Environment.GetEnvironmentVariable("PASSWORD"));
            return api;
        }

        static async Task Until(Func<bool> ok, params GameConnection[] all)
        {
            for (var i = 0; !ok(); i++)
            {
                Assert.True(i < 1000, "too long");
                foreach (var c in all) c.Update();
                await Task.Delay(10);
            }
        }

        [LiveFact]
        public async Task Two_players_build_a_deck_and_play()
        {
            var (a, b) = (await Login("bot1"), await Login("bot2"));
            var list = await a.ImportDeck("30 Forest\n30 Grizzly Bears\n1 No Such Card At All", "en");
            Assert.Single(list.Unknown);
            var deck = await a.CreateDeck("live", "casual", list.Cards, Guid.NewGuid().ToString());
            var draft = new DeckDraft(deck);
            draft.Change(deck.Cards[0].Card, Boards.Main, 1);
            Assert.Equal(61, (await a.SaveDeck(draft)).Size);
            draft.Change(deck.Cards[0].Card, Boards.Side, 1);
            Assert.Equal("deck_changed", (await Assert.ThrowsAsync<ApiException>(() => a.SaveDeck(draft))).Code);
            Assert.Contains(await a.Search("grizz"), c => c.Name == "Grizzly Bears");
            Assert.Contains(await a.Profiles(), p => p.Id == "current" && p.ReleasedAt == null);

            var game = await a.CreateGame("Ann", deck.Id, "current", Guid.NewGuid().ToString());
            var joined = await b.JoinGame(game.Code, "Bob", (await b.Decks())[0].Id);
            Assert.Equal((1u, 2u, "active"), (game.Seat, joined.Seat, joined.Status));
            using var ann = new GameConnection(() => new WebSocket(), a.Socket(game), a.Token);
            using var bob = new GameConnection(() => new WebSocket(), b.Socket(joined), b.Token);
            var told = new List<string>();
            var refused = new List<ErrorCode>();
            bob.Happened += e => told.Add(new Texts("en").Tell(e, bob.Model));
            bob.Refused += e => refused.Add(e.Code);
            ann.Start();
            bob.Start();
            await Until(() => ann.Model.View != null && bob.Connected.Count == 2, ann, bob);
            Assert.Equal(7u, ann.Model.Zone(1, Zone.Hand).Count);

            ann.Send(new Command { Keep = new Keep() });
            ann.Send(new Command { Draw = new Draw { Count = 1 } });
            ann.Send(new Command { Chat = new Chat { Text = "hello" } });
            bob.Send(new Command { Draw = new Draw { Count = 5000 } });
            await Until(() => told.Contains("Ann: hello") && refused.Count == 1 && ann.Waiting == 0, ann, bob);
            Assert.Contains("Ann draws 1 card(s)", told);
            Assert.Equal(8u, bob.Model.Zone(1, Zone.Hand).Count);
            Assert.DoesNotContain(bob.Model.Objects, o => o.Owner == 1 && o.Zone == Zone.Hand);

            var card = ann.Model.Zone(1, Zone.Hand).Ids[0];
            ann.Send(CardActions.For(ann.Model, card).Single(x => x.Key == "to_battlefield").Command);
            await Until(() => bob.Model.Zone(1, Zone.Battlefield).Count == 1, ann, bob);
            ann.Send(new Command { Concede = new Concede() });
            await Until(() => bob.Model.View.Outcome.Finished, ann, bob);
            Assert.Equal(2u, bob.Model.View.Outcome.Winner);
            await a.DeleteDeck(deck.Id);
        }

        [LiveFact]
        public async Task One_player_against_the_horde()
        {
            var b = await Login("bot2");
            var game = await b.CreateHorde("Bob", (await b.Decks())[0].Id, "current", 1, Guid.NewGuid().ToString());
            Assert.Equal(("horde", "active"), (game.Mode, game.Status));
            using var bob = new GameConnection(() => new WebSocket(), b.Socket(game), b.Token);
            var told = new List<string>();
            bob.Happened += e => told.Add(new Texts("en").Tell(e, bob.Model));
            bob.Start();
            await Until(() => bob.Model.View != null, bob);
            Assert.Equal(2u, bob.Model.Horde.Seat);
            bob.Send(new Command { Keep = new Keep() });
            bob.Send(new Command { EndTurn = new EndTurn() });
            await Until(() => told.Contains("Horde: leaves you time to settle") && bob.Model.MyTurn, bob);
            bob.Send(new Command { MoveTop = new MoveTop { Count = 30, To = Zone.Graveyard, Seat = 2 } });
            await Until(() => bob.Model.View.Outcome.Finished, bob);
            Assert.True(bob.Model.Won);
        }
    }
}
