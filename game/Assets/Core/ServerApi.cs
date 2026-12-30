using System;
using System.Collections.Generic;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text;
using System.Threading.Tasks;
using Newtonsoft.Json;
using Newtonsoft.Json.Serialization;

namespace Mtg.Core
{
    // The answers of server/openapi.yaml, with the fields the game uses.
    public sealed class Session { public string Token; }
    public sealed class GamePlayer { public uint Seat; public string Name; }
    public sealed class GameInfo { public string Id, Code, Mode, RulesProfile, Status; public uint Seat, Winner; public int Size; public List<GamePlayer> Players; }
    public sealed class RulesProfile { public string Id, Name, ReleasedAt, Mulligan; public List<string> Notes; }
    public sealed class DeckSummary { public string Id, Name, Format; public int Version, Size; }
    public sealed class Images { public string Small, Normal, Large; }
    public sealed class Face { public string Name, PrintedName; public Images Images; }
    public sealed class CardInfo
    {
        public string ScryfallId, Name, PrintedName, TypeLine, ManaCost;
        public Images Images;
        public List<Face> Faces;
        [JsonIgnore] public string Shown => string.IsNullOrEmpty(PrintedName) ? Name : PrintedName;
    }
    public sealed class DeckCard { public string ScryfallId; public int Quantity; public string Board; public CardInfo Card; }
    public sealed class DeckStats { public List<int> Curve; public Dictionary<string, int> Types, Colors; }
    public sealed class DeckProblem { public string Code, ScryfallId; public int Count, Limit; }
    public sealed class Deck
    {
        public string Id, Name, Format;
        public int Version, Size;
        public List<DeckCard> Cards;
        public DeckStats Stats;
        public List<DeckProblem> Problems;
    }
    public sealed class CardName { public string ScryfallId, Name, TypeLine, ManaCost, Image; }
    public sealed class ImportedList { public List<DeckCard> Cards; public List<string> Unknown; }

    /// The server said no, or did not answer: then the code is "unreachable".
    public sealed class ApiException : Exception
    {
        public readonly string Code;
        /// Cards refused by the version of the rules.
        public readonly List<string> Cards;
        public ApiException(string code, List<string> cards = null, Exception inner = null) : base(code, inner) =>
            (Code, Cards) = (code, cards ?? new List<string>());
    }

    public sealed class ServerApi
    {
        static readonly JsonSerializerSettings json = new JsonSerializerSettings
        {
            ContractResolver = new DefaultContractResolver { NamingStrategy = new SnakeCaseNamingStrategy { ProcessDictionaryKeys = false } },
            DateParseHandling = DateParseHandling.None,
        };
        readonly HttpClient http;

        public ServerApi(string url, HttpMessageHandler handler = null)
        {
            Url = url.TrimEnd('/');
            http = new HttpClient(handler ?? new HttpClientHandler()) { Timeout = TimeSpan.FromSeconds(20) };
        }

        public string Url { get; }
        public string Token { get; set; }

        // Filled by the JSON reader.
#pragma warning disable CS0649
        sealed class ErrorBody { public ErrorDetail Error; }
        sealed class ErrorDetail { public string Code; public List<string> Cards; }
        sealed class DeckList { public List<DeckSummary> Decks; }
        sealed class GameList { public List<GameInfo> Games; }
        sealed class ProfileList { public List<RulesProfile> Profiles; }
        sealed class CardNameList { public List<CardName> Results; }
#pragma warning restore CS0649

        async Task<T> Call<T>(HttpMethod method, string path, object body = null, string key = null)
        {
            var request = new HttpRequestMessage(method, Url + path);
            if (Token != null) request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", Token);
            if (key != null) request.Headers.Add("Idempotency-Key", key);
            if (body != null) request.Content = new StringContent(JsonConvert.SerializeObject(body, json), Encoding.UTF8, "application/json");
            string text;
            HttpResponseMessage answer;
            try
            {
                answer = await http.SendAsync(request);
                text = await answer.Content.ReadAsStringAsync();
            }
            catch (Exception e) when (e is HttpRequestException || e is OperationCanceledException)
            {
                throw new ApiException("unreachable", null, e);
            }
            try
            {
                if (answer.IsSuccessStatusCode) return JsonConvert.DeserializeObject<T>(text, json);
                var error = JsonConvert.DeserializeObject<ErrorBody>(text, json)?.Error;
                throw new ApiException(error?.Code ?? "unreachable", error?.Cards);
            }
            // Something else than the API answered, such as a proxy.
            catch (JsonException e) { throw new ApiException("unreachable", null, e); }
        }

        static string Escape(string s) => Uri.EscapeDataString(s);

        public async Task Login(string email, string password)
        {
            Token = null;
            Token = (await Call<Session>(HttpMethod.Post, "/api/auth/login", new { email, password })).Token;
        }

        public async Task<List<DeckSummary>> Decks() => (await Call<DeckList>(HttpMethod.Get, "/api/decks")).Decks;
        public Task<Deck> Deck(string id) => Call<Deck>(HttpMethod.Get, "/api/decks/" + Escape(id));
        public Task<Deck> CreateDeck(string name, string format, List<DeckCard> cards, string key) =>
            Call<Deck>(HttpMethod.Post, "/api/decks", new { name, format, cards = Entries(cards) }, key);
        public Task<Deck> SaveDeck(DeckDraft d) =>
            Call<Deck>(HttpMethod.Put, "/api/decks/" + Escape(d.Id), new { version = d.Version, name = d.Name, format = d.Format, cards = Entries(d.Cards) });
        public Task DeleteDeck(string id) => Call<object>(HttpMethod.Delete, "/api/decks/" + Escape(id));
        public Task<ImportedList> ImportDeck(string text, string lang) => Call<ImportedList>(HttpMethod.Post, "/api/decks/import", new { text, lang });
        public async Task<List<CardName>> Search(string q) =>
            (await Call<CardNameList>(HttpMethod.Get, "/api/cards/search?limit=20&q=" + Escape(q))).Results;

        public async Task<List<RulesProfile>> Profiles() => (await Call<ProfileList>(HttpMethod.Get, "/api/games/profiles")).Profiles;
        public async Task<List<GameInfo>> Games() => (await Call<GameList>(HttpMethod.Get, "/api/games")).Games;
        public Task<GameInfo> Game(string id) => Call<GameInfo>(HttpMethod.Get, "/api/games/" + Escape(id));
        /// The same key sent again creates nothing more.
        public Task<GameInfo> CreateGame(string name, string deck_id, string rules_profile, string key) =>
            Call<GameInfo>(HttpMethod.Post, "/api/games", new { name, deck_id, rules_profile }, key);
        /// One to three players against the horde. Alone, the game starts at once.
        public Task<GameInfo> CreateHorde(string name, string deck_id, string rules_profile, int players, string key) =>
            Call<GameInfo>(HttpMethod.Post, "/api/games", new { name, deck_id, rules_profile, mode = "horde", players }, key);
        public Task<GameInfo> JoinGame(string code, string name, string deck_id) =>
            Call<GameInfo>(HttpMethod.Post, "/api/games/join", new { code, name, deck_id });
        public Task CancelGame(string id) => Call<object>(HttpMethod.Delete, "/api/games/" + Escape(id));
        /// http becomes ws, and https wss.
        public Uri Socket(GameInfo g) => new Uri("ws" + Url.Substring(4) + "/api/games/" + Escape(g.Id) + "/socket");

        static List<object> Entries(IEnumerable<DeckCard> cards)
        {
            var all = new List<object>();
            foreach (var c in cards) all.Add(new { scryfall_id = c.ScryfallId, quantity = c.Quantity, board = c.Board });
            return all;
        }
    }
}
