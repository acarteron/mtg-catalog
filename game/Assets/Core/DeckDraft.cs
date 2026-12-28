using System;
using System.Collections.Generic;
using System.Linq;

namespace Mtg.Core
{
    public static class Boards { public const string Main = "main", Side = "side", Maybe = "maybe", Commander = "commander"; }

    /// A deck being changed. The server computes the statistics and checks the rules when it is saved.
    public sealed class DeckDraft
    {
        public string Id { get; }
        /// Version the changes were made on: the server refuses them if it has a newer one.
        public int Version { get; }
        public string Name { get; private set; }
        public string Format { get; private set; }
        public List<DeckCard> Cards { get; }
        public bool Changed { get; private set; }

        public DeckDraft(Deck d) => (Id, Version, Name, Format, Cards) = (d.Id, d.Version, d.Name, d.Format, d.Cards.ToList());

        public int Count(string board) => Cards.Where(c => c.Board == board).Sum(c => c.Quantity);

        public void Rename(string name, string format)
        {
            Changed |= name != Name || format != Format;
            (Name, Format) = (name, format);
        }

        public void Change(CardInfo card, string board, int delta)
        {
            var line = Cards.Find(c => c.ScryfallId == card.ScryfallId && c.Board == board);
            var quantity = Math.Max(0, Math.Min(250, (line?.Quantity ?? 0) + delta));
            if (quantity == (line?.Quantity ?? 0)) return;
            Changed = true;
            if (line == null) Cards.Add(new DeckCard { ScryfallId = card.ScryfallId, Quantity = quantity, Board = board, Card = card });
            else if (quantity == 0) Cards.Remove(line);
            // A copy: the line may be shared with the deck this draft was made from.
            else Cards[Cards.IndexOf(line)] = new DeckCard { ScryfallId = line.ScryfallId, Quantity = quantity, Board = board, Card = line.Card };
        }
    }
}
