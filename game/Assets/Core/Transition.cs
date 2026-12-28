using System.Collections.Generic;
using Mtg.Protocol;

namespace Mtg.Core
{
    /// How the cards of the table follow an event, to animate it. The keys are those of Spot.
    public sealed class Transition
    {
        /// New key of a card to the one it had before.
        public readonly Dictionary<string, string> Same = new Dictionary<string, string>();
        /// Where a card that was not seen before comes from.
        public readonly Dictionary<string, Spot> From = new Dictionary<string, Spot>();
        /// Where a card that will not be seen any more goes, by its old key.
        public readonly Dictionary<string, Spot> To = new Dictionary<string, Spot>();

        /// The model has already applied the event.
        public static Transition Of(Event e, GameModel m)
        {
            var t = new Transition();
            if (e.Happened == null) return t;
            var drawn = new Dictionary<uint, uint>();
            foreach (var x in e.Happened.Motions)
            {
                var mine = x.Owner == m.You;
                var key = x.ToId == 0 ? null : "o" + x.ToId;
                if (key == null && x.To == Zone.Hand)
                {
                    // Hidden cards of a hand have no number: the new ones are at its end.
                    drawn.TryGetValue(x.Owner, out var n);
                    drawn[x.Owner] = ++n;
                    key = $"h{x.Owner}-{(long)m.Zone(x.Owner, Zone.Hand).Count - n}";
                }
                if (key != null && x.FromId != 0) t.Same[key] = "o" + x.FromId;
                else if (key != null) t.From[key] = Of(x.Owner, x.From, mine);
                if (x.FromId != 0) t.To["o" + x.FromId] = Of(x.Owner, x.To, mine);
            }
            return t;
        }

        static Spot Of(uint seat, Zone zone, bool mine) => zone switch
        {
            Zone.Hand => new Spot { Seat = seat, Zone = zone, Z = mine ? Layout.HandZ : -Layout.HandZ, Scale = 0.8f, Far = !mine },
            Zone.Battlefield => Layout.OnField(500, 500, mine),
            _ => Layout.Pile(seat, zone, mine),
        };
    }
}
