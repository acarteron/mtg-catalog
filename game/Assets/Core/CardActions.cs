using System.Collections.Generic;
using System.Linq;
using Mtg.Protocol;
using Object = Mtg.Protocol.Object;

namespace Mtg.Core
{
    /// Something the player can do with a card: a text key and the command to send.
    public sealed class CardAction
    {
        public string Key;
        public Command Command;
        /// The other card concerned, or 0.
        public uint Target;
    }

    /// The actions offered for a card. This only spares useless buttons: the server decides.
    public static class CardActions
    {
        public static readonly string[] AllKeys =
        {
            "to_battlefield", "to_stack", "to_hand", "to_graveyard", "to_exile", "to_library_top", "to_library_bottom", "to_command",
            "face_down", "tap", "untap", "attack", "stop_attack", "block", "stop_block", "add_counter", "remove_counter",
            "add_loyalty", "remove_loyalty", "add_damage", "remove_damage", "detach", "turn_up", "turn_down", "other_face", "copy", "give", "reveal",
        };

        public static List<CardAction> For(GameModel m, uint id)
        {
            var all = new List<CardAction>();
            var o = m.Find(id);
            if (o == null || m.View.Outcome.Finished) return all;
            void Add(string key, Command c, uint target = 0) => all.Add(new CardAction { Key = key, Command = c, Target = target });
            void To(string key, Zone zone, bool bottom = false, bool faceDown = false)
            {
                if (o.Zone == zone && zone != Zone.Library) return;
                Add(key, Move(id, zone, bottom, faceDown));
            }

            var table = o.Zone == Zone.Battlefield || o.Zone == Zone.Stack;
            if (m.Mine(o))
            {
                // The horde has neither a hand nor a commander.
                var horde = m.Player(o.Owner).Automatic;
                if (o.Zone == Zone.Battlefield) OnBattlefield(m, o, Add);
                if (o.Zone != Zone.Battlefield) To("to_battlefield", Zone.Battlefield);
                if (!table) To("to_stack", Zone.Stack);
                To("to_graveyard", Zone.Graveyard);
                if (!horde) To("to_hand", Zone.Hand);
                To("to_exile", Zone.Exile);
                To("to_library_top", Zone.Library);
                To("to_library_bottom", Zone.Library, bottom: true);
                if (o.Zone == Zone.Hand)
                {
                    To("face_down", Zone.Battlefield, faceDown: true);
                    Add("reveal", new Command { Reveal = new Reveal { Ids = { id } } });
                }
                if (!o.Token && !horde) To("to_command", Zone.Command);
                if (table)
                {
                    Add(o.FaceDown ? "turn_up" : "turn_down", new Command { TurnOver = new TurnOver { Id = id, FaceDown = !o.FaceDown, Turned = o.Turned } });
                    if (!string.IsNullOrEmpty(o.Card?.BackImage))
                        Add("other_face", new Command { TurnOver = new TurnOver { Id = id, FaceDown = o.FaceDown, Turned = !o.Turned } });
                    foreach (var p in m.View.Players.Where(p => p.Seat != o.Controller && !p.Conceded))
                        Add("give", new Command { GiveControl = new GiveControl { Id = id, Seat = p.Seat } });
                }
            }
            if (o.Card != null) Add("copy", new Command { Copy = new Copy { Id = id } });
            return all;
        }

        delegate void Adder(string key, Command c, uint target = 0);

        static void OnBattlefield(GameModel m, Object o, Adder add)
        {
            add(o.Tapped ? "untap" : "tap", Tap(o));
            if (o.Controller == m.You)
            {
                Combat(m, o, add);
            }
            Command Counters(string kind, int delta) => new Command { AddCounters = new AddCounters { Id = o.Id, Kind = kind, Delta = delta } };
            add("add_counter", Counters("+1/+1", 1));
            if (o.Counters.ContainsKey("+1/+1")) add("remove_counter", Counters("+1/+1", -1));
            if (o.Counters.ContainsKey("loyalty") || (o.Card?.TypeLine ?? "").Contains("Planeswalker"))
            {
                add("add_loyalty", Counters("loyalty", 1));
                if (o.Counters.ContainsKey("loyalty")) add("remove_loyalty", Counters("loyalty", -1));
            }
            add("add_damage", new Command { MarkDamage = new MarkDamage { Id = o.Id, Delta = 1 } });
            if (o.Damage > 0) add("remove_damage", new Command { MarkDamage = new MarkDamage { Id = o.Id, Delta = -1 } });
            if (o.AttachedTo != 0) add("detach", new Command { Attach = new Attach { Id = o.Id } });
        }

        /// The server replaces the whole list of attackers or blockers: the others are named again.
        static void Combat(GameModel m, Object o, Adder add)
        {
            var mine = m.Objects.Where(x => x.Controller == m.You && x.Zone == Zone.Battlefield && x.Id != o.Id).ToList();
            var attackers = mine.Where(x => x.Attacking != 0).Select(x => new Attacker { Id = x.Id, Seat = x.Attacking }).ToList();
            var blockers = mine.Where(x => x.Blocking != 0).Select(x => new Blocker { Id = x.Id, Attacker = x.Blocking }).ToList();
            if (o.Attacking != 0) add("stop_attack", new Command { DeclareAttackers = new DeclareAttackers { Attackers = { attackers } } });
            else if (m.MyTurn)
                foreach (var p in m.Others)
                    add("attack", new Command { DeclareAttackers = new DeclareAttackers { Attackers = { attackers, new[] { new Attacker { Id = o.Id, Seat = p.Seat } } } } });
            if (o.Blocking != 0) add("stop_block", new Command { DeclareBlockers = new DeclareBlockers { Blockers = { blockers } } });
            foreach (var a in m.Objects.Where(x => x.Attacking == m.You && x.Id != o.Blocking))
                add("block", new Command { DeclareBlockers = new DeclareBlockers { Blockers = { blockers, new[] { new Blocker { Id = o.Id, Attacker = a.Id } } } } }, a.Id);
        }

        public static Command Tap(Object o) => new Command { Tap = new Tap { Ids = { o.Id }, Tapped = !o.Tapped } };

        public static Command Move(uint id, Zone to, bool bottom = false, bool faceDown = false, uint x = 500, uint y = 350) =>
            new Command { Move = new Move { Ids = { id }, To = to, Bottom = bottom, FaceDown = faceDown, X = x, Y = y } };
    }
}
