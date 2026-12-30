using System;
using System.Collections.Generic;
using System.Linq;
using Mtg.Protocol;

namespace Mtg.Core
{
    /// Where a card is on the table. X goes right and Z away from the reader; Order tells which card
    /// is above when two overlap. A card is 1 wide.
    public struct Spot
    {
        /// The same for a card as long as it does not change zone.
        public string Key;
        /// 0 for a card that is only known to be there.
        public uint Id;
        public uint Seat;
        public Zone Zone;
        public float X, Z, Scale;
        public int Order;
        public bool FaceUp, Tapped;
        /// Seen from the other side of the table.
        public bool Far;
        /// Number of cards of a pile, shown on its first card.
        public uint Count;
    }

    public static class Layout
    {
        public const float HalfWidth = 9, HandZ = -5.1f, Ratio = 1.4f;
        const float FieldHalfWidth = 6.4f, FieldNear = 0.85f, FieldFar = 3.35f, PileX = 8.1f, HandEdge = -4.2f;
        static readonly Zone[] piles = { Zone.Library, Zone.Graveyard, Zone.Exile };

        public static Spot OnField(uint x, uint y, bool mine)
        {
            var side = mine ? 1 : -1;
            return new Spot
            {
                X = side * (x / 1000f * 2 - 1) * FieldHalfWidth,
                Z = -side * (FieldNear + y / 1000f * (FieldFar - FieldNear)),
                Scale = 1, Zone = Zone.Battlefield, Far = !mine,
            };
        }

        /// The coordinates to give the server for a place on the side of the reader.
        public static (uint, uint) ToField(float x, float z)
        {
            uint Bound(float v) => (uint)Math.Round(Math.Max(0, Math.Min(1, v)) * 1000);
            return (Bound((x / FieldHalfWidth + 1) / 2), Bound((-z - FieldNear) / (FieldFar - FieldNear)));
        }

        public static Spot Pile(uint seat, Zone zone, bool mine)
        {
            var side = mine ? 1 : -1;
            var p = new Spot { Seat = seat, Zone = zone, Scale = 0.9f, Far = !mine };
            if (zone == Zone.Command) (p.X, p.Z) = (-side * PileX, -side * 3.6f);
            else (p.X, p.Z) = (side * PileX, -side * (3.6f - 1.35f * Math.Max(0, Array.IndexOf(piles, zone))));
            return p;
        }

        /// Zone of the reader where a card is dropped.
        public static Zone ZoneAt(float x, float z)
        {
            if (z < HandEdge && x < PileX - 0.8f) return Zone.Hand;
            if (x < PileX - 0.8f) return Zone.Battlefield;
            return piles.OrderBy(p => Math.Abs(Pile(0, p, true).Z - z)).First();
        }

        public static List<Spot> All(GameModel m)
        {
            var all = new List<Spot>();
            // Two sides of the table: the reader and the one opposite. The others play out of sight.
            foreach (var p in m.View.Players)
            {
                var mine = p.Seat == m.You;
                if (!mine && p.Seat != m.Facing) continue;
                foreach (var zone in new[] { Zone.Library, Zone.Graveyard, Zone.Exile, Zone.Command }) AddPile(all, m, p.Seat, zone, mine);
                AddHand(all, m, p.Seat, mine);
            }
            var order = 0;
            foreach (var id in m.Zone(0, Zone.Battlefield).Ids)
            {
                var o = m.Find(id);
                if (o == null || (o.Controller != m.You && o.Controller != m.Facing)) continue;
                var place = OnField(o.X, o.Y, o.Controller == m.You);
                // An attacker steps forward, and a card attached goes with the one that carries it.
                if (o.Attacking != 0 || o.Blocking != 0) place.Z += place.Far ? -0.45f : 0.45f;
                // Even numbers: an attached card goes just under the one that carries it.
                order += 2;
                all.Add(Shown(place, m, o, order));
            }
            for (var i = 0; i < all.Count; i++)
            {
                var o = all[i].Id == 0 ? null : m.Find(all[i].Id);
                if (o == null || o.AttachedTo == 0) continue;
                var host = all.FindIndex(p => p.Id == o.AttachedTo);
                if (host < 0) continue;
                var place = all[i];
                (place.X, place.Z, place.Order) = (all[host].X + 0.25f, all[host].Z + 0.35f, all[host].Order - 1);
                all[i] = place;
            }
            var stack = m.Zone(0, Zone.Stack).Ids;
            for (var i = 0; i < stack.Count; i++)
                if (m.Find(stack[i]) is var o && o != null)
                    all.Add(Shown(new Spot { X = -PileX + 0.12f * i, Z = 0.15f * i, Scale = 1.1f }, m, o, i));
            return all;
        }

        /// The card at a point of the table, the one above if there are several.
        public static Spot? At(IEnumerable<Spot> places, float x, float z)
        {
            Spot? found = null;
            foreach (var p in places)
            {
                var (w, h) = p.Tapped ? (Ratio, 1f) : (1f, Ratio);
                if (Math.Abs(x - p.X) <= w * p.Scale / 2 && Math.Abs(z - p.Z) <= h * p.Scale / 2 && (found == null || p.Order >= found.Value.Order)) found = p;
            }
            return found;
        }

        static Spot Shown(Spot p, GameModel m, Protocol.Object o, int order)
        {
            (p.Id, p.Key, p.Zone, p.Order) = (o.Id, "o" + o.Id, o.Zone, order);
            p.Seat = o.Controller;
            p.FaceUp = o.Card != null && !o.FaceDown;
            p.Tapped = o.Tapped;
            return p;
        }

        /// Only the first two cards of a pile are placed: the second one shows while the first moves away.
        static void AddPile(List<Spot> all, GameModel m, uint seat, Zone zone, bool mine)
        {
            var z = m.Zone(seat, zone);
            var place = Pile(seat, zone, mine);
            // A library is listed from its top, the other piles from the oldest.
            var top = zone == Zone.Library ? 0 : (int)z.Count - 1;
            var step = zone == Zone.Library ? 1 : -1;
            for (var i = 0; i < Math.Min(2, z.Count); i++)
            {
                var at = top + i * step;
                var o = at < z.Ids.Count && z.Ids[at] != 0 ? m.Find(z.Ids[at]) : null;
                var p = o == null ? place : Shown(place, m, o, 0);
                (p.Seat, p.Zone, p.Order, p.Tapped) = (seat, zone, 1 - i, false);
                p.Key = o == null ? $"p{seat}-{zone}-{i}" : p.Key;
                p.Count = i == 0 ? z.Count : 0;
                all.Add(p);
            }
        }

        static void AddHand(List<Spot> all, GameModel m, uint seat, bool mine)
        {
            var z = m.Zone(seat, Zone.Hand);
            var n = (int)z.Count;
            var side = mine ? 1 : -1;
            var scale = mine ? 1.25f : 0.8f;
            var step = n < 2 ? 0 : Math.Min(scale * 1.02f, 12.5f / (n - 1));
            for (var i = 0; i < n; i++)
            {
                var o = i < z.Ids.Count && z.Ids[i] != 0 ? m.Find(z.Ids[i]) : null;
                var p = new Spot { X = side * (i - (n - 1) / 2f) * step, Z = side * HandZ, Scale = scale, Far = !mine };
                if (o != null) p = Shown(p, m, o, 0);
                (p.Seat, p.Zone, p.Order) = (seat, Zone.Hand, i);
                if (o == null) p.Key = $"h{seat}-{i}";
                all.Add(p);
            }
        }
    }
}
