using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Threading;
using System.Threading.Tasks;
using Google.Protobuf;
using Mtg.Core;
using Mtg.Protocol;
using Xunit;

namespace Mtg.Tests
{
    /// A server in memory: each connection is a pair of queues.
    class FakeSocket : ISocket
    {
        public readonly BlockingCollection<ClientMessage> Sent = new();
        public readonly BlockingCollection<byte[]> ToClient = new();
        public bool Refuse;
        public string Token;

        public Task Connect(Uri uri, string token, CancellationToken stop)
        {
            Token = token;
            return Refuse ? Task.FromException(new Exception("refused")) : Task.CompletedTask;
        }
        public Task Send(byte[] data, CancellationToken stop)
        {
            Sent.Add(ClientMessage.Parser.ParseFrom(data));
            return Task.CompletedTask;
        }
        public Task<byte[]> Receive(CancellationToken stop) => Task.Run(() => ToClient.Take(stop));
        public void Dispose() { }

        public void Say(ServerMessage m) => ToClient.Add(m.ToByteArray());
        public void Cut() => ToClient.Add(null);
        public ClientMessage Next() => Sent.TryTake(out var m, 5000) ? m : throw new TimeoutException("nothing sent");
    }

    public class ConnectionTests : IDisposable
    {
        readonly List<FakeSocket> sockets = Enumerable.Range(0, 4).Select(_ => new FakeSocket()).ToList();
        readonly GameConnection c;
        int opened;

        public ConnectionTests()
        {
            c = new GameConnection(() => sockets[opened++], new Uri("ws://x"), "token") { RetryAfter = TimeSpan.FromMilliseconds(10) };
        }
        public void Dispose() => c.Dispose();

        void Until(Func<bool> ok)
        {
            for (var i = 0; !ok(); i++)
            {
                Assert.True(i < 500, "too long");
                c.Update();
                Thread.Sleep(10);
            }
        }

        [Fact]
        public void Says_hello_then_follows_the_game()
        {
            c.Start();
            Assert.Equal(0ul, sockets[0].Next().Hello.LastSeq);
            Assert.Equal("token", sockets[0].Token);
            var events = new List<Event>();
            c.Happened += events.Add;
            sockets[0].Say(Golden.Server("snapshot"));
            sockets[0].Say(Golden.Server("event"));
            sockets[0].Say(Golden.Server("event"));
            Until(() => c.Model.Seq == 8);
            c.Update();
            Assert.Single(events);
            Assert.True(c.Online);
        }

        [Fact]
        public void After_a_cut_asks_for_what_was_missed_and_sends_unanswered_commands_again()
        {
            sockets[1].Refuse = true;
            c.Start();
            sockets[0].Next();
            sockets[0].Say(Golden.Server("snapshot"));
            Until(() => c.Model.Seq == 7);
            c.Send(new Command { Draw = new Draw { Count = 1 } });
            c.Send(new Command { Pass = new Pass() });
            var (first, second) = (sockets[0].Next().Command.ClientCmdId, sockets[0].Next().Command.ClientCmdId);
            Assert.NotEqual(first, second);
            sockets[0].Say(new ServerMessage { Ack = new Ack { ClientCmdId = first } });
            Until(() => c.Waiting == 1);
            sockets[0].Cut();
            Until(() => !c.Online);
            Assert.Equal(7ul, sockets[2].Next().Hello.LastSeq);
            Assert.Equal(second, sockets[2].Next().Command.ClientCmdId);
        }

        [Fact]
        public void A_refusal_is_told_and_not_sent_again()
        {
            c.Start();
            sockets[0].Next();
            sockets[0].Say(Golden.Server("snapshot"));
            Error told = null;
            c.Refused += e => told = e;
            c.Send(new Command { Draw = new Draw { Count = 99 } });
            var id = sockets[0].Next().Command.ClientCmdId;
            sockets[0].Say(new ServerMessage { Error = new Error { ClientCmdId = id, Code = ErrorCode.Illegal } });
            Until(() => told != null);
            Assert.Equal(0, c.Waiting);
        }

        [Fact]
        public void A_hole_in_the_events_starts_again_from_a_snapshot()
        {
            c.Start();
            sockets[0].Next();
            sockets[0].Say(Golden.Server("snapshot"));
            var e = Golden.Server("event");
            e.Event.Seq = 12;
            sockets[0].Say(e);
            Until(() => opened == 2);
            Assert.Equal(0ul, sockets[1].Next().Hello.LastSeq);
        }
    }

    class FakeHttp : HttpMessageHandler
    {
        public HttpRequestMessage Request;
        public string Body;
        public HttpStatusCode Status = HttpStatusCode.OK;
        public string Answer = "{}";

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage r, CancellationToken stop)
        {
            Request = r;
            Body = r.Content == null ? null : await r.Content.ReadAsStringAsync(stop);
            return new HttpResponseMessage(Status) { Content = new StringContent(Answer) };
        }
    }

    public class ApiTests
    {
        readonly FakeHttp http = new();
        ServerApi Api() => new ServerApi("https://host/", http) { Token = "t" };

        [Fact]
        public async Task Sends_the_token_and_reads_the_decks()
        {
            http.Answer = @"{""decks"":[{""id"":""d"",""name"":""Elfes"",""format"":""modern"",""version"":3,""size"":60}]}";
            var decks = await Api().Decks();
            Assert.Equal(("Elfes", 60), (decks[0].Name, decks[0].Size));
            Assert.Equal("Bearer t", http.Request.Headers.Authorization.ToString());
            Assert.Equal("https://host/api/decks", http.Request.RequestUri.ToString());
        }

        [Fact]
        public async Task Creates_a_game_with_a_key()
        {
            http.Answer = @"{""id"":""g"",""code"":""K7PQ2M"",""status"":""waiting"",""seat"":1,""players"":[{""seat"":1,""name"":""Zoé""}]}";
            var g = await Api().CreateGame("Zoé", "d", "9e", "a-key-to-retry");
            Assert.Equal("K7PQ2M", g.Code);
            Assert.Equal("a-key-to-retry", http.Request.Headers.GetValues("Idempotency-Key").Single());
            Assert.Equal(@"{""name"":""Zoé"",""deck_id"":""d"",""rules_profile"":""9e""}", http.Body);
            Assert.Equal("wss://host/api/games/g/socket", Api().Socket(g).ToString());
        }

        [Fact]
        public async Task Creates_a_game_against_the_horde()
        {
            http.Answer = @"{""id"":""g"",""mode"":""horde"",""status"":""waiting"",""size"":2,""players"":[]}";
            var g = await Api().CreateHorde("Zoé", "d", "9e", 2, "a-key-to-retry");
            Assert.Equal(("horde", 2), (g.Mode, g.Size));
            Assert.Equal(@"{""name"":""Zoé"",""deck_id"":""d"",""rules_profile"":""9e"",""mode"":""horde"",""players"":2}", http.Body);
        }

        [Fact]
        public async Task Gives_the_code_of_an_error_with_its_cards()
        {
            http.Status = HttpStatusCode.BadRequest;
            http.Answer = @"{""error"":{""code"":""cards_not_allowed"",""message"":""m"",""cards"":[""Shock""]}}";
            var e = await Assert.ThrowsAsync<ApiException>(() => Api().JoinGame("X", "n", "d"));
            Assert.Equal("cards_not_allowed", e.Code);
            Assert.Equal(new[] { "Shock" }, e.Cards);
            http.Answer = "<html>bad gateway</html>";
            e = await Assert.ThrowsAsync<ApiException>(() => Api().Games());
            Assert.Equal("unreachable", e.Code);
        }
    }

    public class DeckTests
    {
        static CardInfo Card(string id) => new CardInfo { ScryfallId = id, Name = id };

        [Fact]
        public void Adding_removing_and_moving_cards()
        {
            var d = new DeckDraft(new Deck { Id = "d", Version = 2, Name = "n", Format = "modern", Cards = new List<DeckCard>() });
            d.Change(Card("a"), Boards.Main, 3);
            d.Change(Card("a"), Boards.Main, 1);
            d.Change(Card("b"), Boards.Main, 1);
            d.Change(Card("a"), Boards.Side, 1);
            d.Change(Card("b"), Boards.Main, -5);
            Assert.True(d.Changed);
            Assert.Equal(new[] { ("a", 4, "main"), ("a", 1, "side") }, d.Cards.Select(c => (c.ScryfallId, c.Quantity, c.Board)));
            Assert.Equal(4, d.Count(Boards.Main));
        }

        [Fact]
        public async Task Saves_what_the_server_expects()
        {
            var http = new FakeHttp { Answer = @"{""id"":""d"",""version"":3,""cards"":[]}" };
            var d = new DeckDraft(new Deck { Id = "d", Version = 2, Name = "n", Format = "modern", Cards = new List<DeckCard>() });
            d.Change(Card("a"), Boards.Main, 2);
            var saved = await new ServerApi("http://h", http).SaveDeck(d);
            Assert.Equal(3, saved.Version);
            Assert.Equal(HttpMethod.Put, http.Request.Method);
            Assert.Equal(@"{""version"":2,""name"":""n"",""format"":""modern"",""cards"":[{""scryfall_id"":""a"",""quantity"":2,""board"":""main""}]}", http.Body);
        }
    }
}
