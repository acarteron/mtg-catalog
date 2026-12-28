using System;
using System.Collections.Generic;
using System.Linq;
using Mtg.Protocol;
using Object = Mtg.Protocol.Object;

namespace Mtg.Core
{
    /// An event came without the one before it: the client must ask for a snapshot.
    public sealed class MissingEventException : Exception
    {
        public MissingEventException(ulong have, ulong got) : base($"event {got} after {have}") { }
    }

    /// What the player sees of the game. Follows the events of the server, decides nothing.
    public sealed class GameModel
    {
        readonly SortedDictionary<uint, Object> objects = new SortedDictionary<uint, Object>();

        public ulong Seq { get; private set; }
        public uint You { get; private set; }
        /// Everything but the objects, which are in Objects. Null before the first snapshot.
        public View View { get; private set; }
        public IReadOnlyCollection<Object> Objects => objects.Values;
        public Player Me => Player(You);
        public bool MyTurn => View.Turn.Active == You;

        public void Load(Snapshot s)
        {
            (Seq, You) = (s.Seq, s.You);
            View = s.View.Clone();
            objects.Clear();
            foreach (var o in View.Objects) objects[o.Id] = o;
            View.Objects.Clear();
        }

        /// False when the event was already applied.
        public bool Apply(Event e)
        {
            if (e.Seq <= Seq) return false;
            if (e.Seq != Seq + 1) throw new MissingEventException(Seq, e.Seq);
            Seq = e.Seq;
            foreach (var id in e.Gone) objects.Remove(id);
            foreach (var o in e.Objects) objects[o.Id] = o;
            foreach (var z in e.Zones)
                for (var i = 0; i < View.Zones.Count; i++)
                    if (View.Zones[i].Seat == z.Seat && View.Zones[i].Zone == z.Zone) View.Zones[i] = z;
            foreach (var p in e.Players) View.Players[(int)p.Seat - 1] = p;
            if (e.Turn != null) View.Turn = e.Turn;
            if (e.Outcome != null) View.Outcome = e.Outcome;
            return true;
        }

        public View ToView()
        {
            var v = View.Clone();
            v.Objects.AddRange(objects.Values);
            return v;
        }

        public Object Find(uint id) => objects.TryGetValue(id, out var o) ? o : null;

        public Player Player(uint seat) => View.Players[(int)seat - 1];

        /// The battlefield and the stack are shared: they are the same for every seat.
        public ZoneView Zone(uint seat, Zone zone)
        {
            if (zone == Protocol.Zone.Battlefield || zone == Protocol.Zone.Stack) seat = 0;
            return View.Zones.FirstOrDefault(z => z.Seat == seat && z.Zone == zone) ?? new ZoneView { Seat = seat, Zone = zone };
        }

        /// The players still in the game, other than the reader.
        public IEnumerable<Player> Others => View.Players.Where(p => p.Seat != You && !p.Conceded);
    }
}
