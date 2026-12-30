using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Google.Protobuf;
using Mtg.Core;
using Mtg.Protocol;
using Xunit;
using Object = Mtg.Protocol.Object;

namespace Mtg.Tests
{
    public static class Golden
    {
        static string Root()
        {
            var dir = new DirectoryInfo(AppContext.BaseDirectory);
            while (!Directory.Exists(Path.Combine(dir.FullName, "proto", "golden"))) dir = dir.Parent;
            return dir.FullName;
        }

        public static byte[] Bytes(string file) => File.ReadAllBytes(Path.Combine(Root(), "proto", "golden", file));
        public static string[] Lines(string file) => File.ReadAllLines(Path.Combine(Root(), file));

        public static ServerMessage Server(string name) => ServerMessage.Parser.ParseFrom(Bytes(name + ".bin"));

        public static List<ServerMessage> Game(string file = "game")
        {
            var data = Bytes(file + ".frames");
            var all = new List<ServerMessage>();
            for (var i = 0; i < data.Length;)
            {
                var length = BinaryPrimitives.ReadInt32BigEndian(data.AsSpan(i));
                all.Add(ServerMessage.Parser.ParseFrom(data, i + 4, length));
                i += 4 + length;
            }
            return all;
        }

        public static GameModel Model(bool withEvent = false)
        {
            var m = new GameModel();
            m.Load(Server("snapshot").Snapshot);
            if (withEvent) m.Apply(Server("event").Event);
            return m;
        }
    }

    public class ModelTests
    {
        [Fact]
        public void Golden_messages_are_read_and_written_the_same()
        {
            foreach (var name in new[] { "snapshot", "event", "error" })
                Assert.Equal(Golden.Bytes(name + ".bin"), Golden.Server(name).ToByteArray());
            var command = ClientMessage.Parser.ParseFrom(Golden.Bytes("command.bin"));
            Assert.Equal(new uint[] { 12, 40000 }, command.Command.Move.Ids);
            Assert.Equal(Golden.Bytes("command.bin"), command.ToByteArray());
        }

        [Fact]
        public void An_event_changes_the_state()
        {
            var m = Golden.Model(true);
            Assert.Equal(8ul, m.Seq);
            Assert.Null(m.Find(9));
            Assert.True(m.Find(12).Tapped);
            Assert.Equal(2u, m.Zone(1, Zone.Battlefield).Count);
            Assert.Empty(m.Zone(1, Zone.Hand).Ids);
            Assert.Equal(-3, m.Me.Life);
        }

        [Fact]
        public void An_event_seen_twice_changes_nothing_and_a_hole_is_refused()
        {
            var m = Golden.Model(true);
            var e = Golden.Server("event").Event;
            Assert.False(m.Apply(e));
            e.Seq = 10;
            Assert.Throws<MissingEventException>(() => m.Apply(e));
            Assert.Equal(8ul, m.Seq);
        }

        [Theory]
        [InlineData("game")]
        [InlineData("horde")]
        public void A_whole_real_game_ends_in_the_state_the_server_has(string file)
        {
            var m = new GameModel();
            var all = Golden.Game(file);
            foreach (var message in all.Take(all.Count - 1))
            {
                if (message.Snapshot != null) m.Load(message.Snapshot);
                if (message.Event != null) Assert.True(m.Apply(message.Event));
            }
            var last = all[^1].Snapshot;
            Assert.True(m.Seq > 50);
            Assert.Equal(last.Seq, m.Seq);
            Assert.Equal(last.View, m.ToView());
        }
    }

    public class LayoutTests
    {
        [Fact]
        public void My_cards_are_near_me_and_mirror_those_of_the_other()
        {
            Assert.True(Layout.OnField(500, 1000, true).Z < Layout.OnField(500, 0, true).Z);
            var mine = Layout.OnField(100, 700, true);
            var theirs = Layout.OnField(100, 700, false);
            Assert.Equal(mine.X, -theirs.X, 3);
            Assert.Equal(mine.Z, -theirs.Z, 3);
        }

        [Fact]
        public void A_place_on_the_table_gives_back_its_coordinates()
        {
            var p = Layout.OnField(320, 640, true);
            var (x, y) = Layout.ToField(p.X, p.Z);
            Assert.InRange((int)x, 319, 321);
            Assert.InRange((int)y, 639, 641);
            Assert.Equal((0u, 1000u), Layout.ToField(-50, -50));
        }

        [Fact]
        public void Each_visible_card_has_one_place_and_hidden_ones_show_their_back()
        {
            var places = Layout.All(Golden.Model(true));
            Assert.Equal(places.Count, places.Select(p => p.Key).Distinct().Count());
            Assert.False(places.Single(p => p.Id == 5).FaceUp);
            Assert.True(places.Single(p => p.Id == 12).FaceUp);
            Assert.True(places.Single(p => p.Id == 12).Tapped);
            // Bob holds 3 cards: one shown, two hidden.
            Assert.Equal(2, places.Count(p => p.Id == 0 && p.Zone == Zone.Hand && p.Seat == 2 && !p.FaceUp));
            Assert.True(places.Single(p => p.Id == 11).FaceUp);
        }

        [Theory]
        [InlineData("game")]
        [InlineData("horde")]
        public void A_whole_game_always_has_places_with_distinct_keys(string file)
        {
            var m = new GameModel();
            foreach (var message in Golden.Game(file))
            {
                if (message.Snapshot != null) m.Load(message.Snapshot);
                if (message.Event != null) m.Apply(message.Event);
                if (m.View == null) continue;
                var places = Layout.All(m);
                Assert.Equal(places.Count, places.Select(p => p.Key).Distinct().Count());
                // The order is also the height: a card far above the table would not be where it is touched.
                Assert.All(places, p => Assert.InRange(p.Order, 0, 100));
                foreach (var o in m.Objects.Where(o => o.Zone == Zone.Battlefield))
                    Assert.Contains(places, p => p.Id == o.Id);
            }
        }

        [Fact]
        public void Where_a_card_is_dropped_tells_its_zone()
        {
            Assert.Equal(Zone.Battlefield, Layout.ZoneAt(0, -1.5f));
            Assert.Equal(Zone.Hand, Layout.ZoneAt(0, Layout.HandZ));
            foreach (var zone in new[] { Zone.Library, Zone.Graveyard, Zone.Exile })
            {
                var pile = Layout.Pile(1, zone, true);
                Assert.Equal(zone, Layout.ZoneAt(pile.X, pile.Z));
            }
        }
    }

    public class ActionTests
    {
        static string[] Keys(GameModel m, uint id) => CardActions.For(m, id).Select(a => a.Key).ToArray();

        [Fact]
        public void A_card_in_hand_can_be_played_and_one_of_the_other_cannot()
        {
            var m = Golden.Model();
            Assert.Contains("to_battlefield", Keys(m, 9));
            Assert.DoesNotContain("tap", Keys(m, 9));
            Assert.Equal(new[] { "copy" }, Keys(m, 11));
            Assert.Empty(CardActions.For(m, 999));
        }

        [Fact]
        public void A_card_on_the_battlefield_can_be_untapped_and_moved()
        {
            var keys = Keys(Golden.Model(true), 12);
            Assert.Contains("untap", keys);
            Assert.DoesNotContain("tap", keys);
            Assert.Contains("to_graveyard", keys);
            Assert.DoesNotContain("block", keys);
        }

        [Fact]
        public void An_attacker_more_keeps_the_others_and_a_second_time_calls_it_back()
        {
            var m = Golden.Model(true);
            m.View.Turn.Active = 1;
            var a = CardActions.For(m, 12).Single(x => x.Key == "attack").Command.DeclareAttackers;
            Assert.Equal((12u, 2u), (a.Attackers[0].Id, a.Attackers[0].Seat));
            m.Find(5).Attacking = 2;
            a = CardActions.For(m, 12).Single(x => x.Key == "attack").Command.DeclareAttackers;
            Assert.Equal(new uint[] { 5, 12 }, a.Attackers.Select(x => x.Id));
            m.Find(12).Attacking = 2;
            a = CardActions.For(m, 12).Single(x => x.Key == "stop_attack").Command.DeclareAttackers;
            Assert.Equal(new uint[] { 5 }, a.Attackers.Select(x => x.Id));
        }

        [Fact]
        public void A_blocker_is_offered_each_attacker()
        {
            var m = Golden.Model(true);
            m.Find(5).Controller = 2;
            m.Find(5).Attacking = 1;
            var b = CardActions.For(m, 12).Single(x => x.Key == "block");
            Assert.Equal(5u, b.Target);
            Assert.Equal((12u, 5u), (b.Command.DeclareBlockers.Blockers[0].Id, b.Command.DeclareBlockers.Blockers[0].Attacker));
        }
    }

    /// The reader, a partner, and the horde that attacks both.
    public class HordeTests
    {
        static GameModel Model()
        {
            var m = Golden.Model(true);
            var v = m.View;
            v.Players.Add(new Player { Seat = 3, Name = "Horde", Automatic = true, Kept = true });
            v.Turn.Active = 3;
            Object Zombie(uint id, uint target) => new Object
            {
                Id = id, Owner = 3, Controller = 3, Zone = Zone.Battlefield, Attacking = target,
                Card = new Card { Name = "Zombie", TypeLine = "Creature", Power = "2" }, Counters = { ["+1/+1"] = 1 },
            };
            var e = new Event { Seq = m.Seq + 1, Objects = { Zombie(100, 1), Zombie(101, 1), Zombie(102, 2) } };
            var field = m.Zone(0, Zone.Battlefield).Clone();
            field.Ids.Add(new uint[] { 100, 101, 102 });
            field.Count += 3;
            e.Zones.Add(field);
            m.Apply(e);
            return m;
        }

        [Fact]
        public void The_players_act_on_its_cards_and_only_attack_it()
        {
            var m = Model();
            var keys = CardActions.For(m, 100).Select(a => a.Key).ToArray();
            Assert.Contains("to_graveyard", keys);
            Assert.Contains("add_damage", keys);
            Assert.DoesNotContain("to_hand", keys);
            Assert.DoesNotContain("attack", keys);
            m.View.Turn.Active = 1;
            Assert.Equal(3u, CardActions.For(m, 12).Single(a => a.Key == "attack").Command.DeclareAttackers.Attackers[0].Seat);
        }

        [Fact]
        public void Only_unblocked_attackers_of_the_reader_hurt()
        {
            var m = Model();
            Assert.Equal(6, m.Damage);
            m.Find(12).Blocking = 100;
            Assert.Equal(3, m.Damage);
        }

        [Fact]
        public void It_is_opposite_and_one_can_look_at_the_partner_instead()
        {
            var m = Model();
            Assert.Contains(Layout.All(m), p => p.Id == 100);
            Assert.DoesNotContain(Layout.All(m), p => p.Seat == 2);
            m.Facing = 2;
            Assert.DoesNotContain(Layout.All(m), p => p.Seat == 3);
            Assert.Contains(Layout.All(m), p => p.Seat == 2);
        }

        [Fact]
        public void The_players_win_together()
        {
            var m = Model();
            Assert.False(m.Won);
            m.View.Outcome = new Outcome { Finished = true, Winner = 2 };
            Assert.True(m.Won);
            m.View.Outcome.Winner = 3;
            Assert.False(m.Won);
        }

        [Fact]
        public void What_it_does_and_why_is_told_in_words()
        {
            var e = new Event { Actor = 3, Happened = new Happened { Kind = Happened.Types.Kind.Announce, Text = "ease fast-loss low-life" } };
            Assert.Equal("Horde: slows down (you are losing life very fast, you have little life left)", new Texts("en").Tell(e, Model()));
            // Every reason of the rules of the horde has its text.
            var reasons = Golden.Lines("horde/content/pressure.rules").Where(l => l.Trim().StartsWith("then set ")).Select(l => l.Trim().Split(' ')[2]).ToList();
            Assert.NotEmpty(reasons);
            foreach (var word in reasons.SelectMany(r => r.Split('-', 2)).Concat(new[] { "wait", "steady" })) Assert.True(Texts.French.ContainsKey("horde_" + word), word);
        }
    }

    public class TextTests
    {
        [Fact]
        public void Both_languages_have_the_same_texts()
        {
            Assert.Equal(Texts.French.Keys.OrderBy(k => k), Texts.English.Keys.OrderBy(k => k));
            Assert.DoesNotContain(Texts.French.Values.Concat(Texts.English.Values), string.IsNullOrWhiteSpace);
        }

        [Fact]
        public void Every_action_every_event_every_refusal_and_every_phase_has_a_text()
        {
            var keys = CardActions.AllKeys
                .Concat(Enum.GetValues<Happened.Types.Kind>().Skip(1).Select(k => "event_" + k))
                .Concat(Enum.GetValues<ErrorCode>().Skip(1).Select(k => "refused_" + k))
                .Concat(Enum.GetValues<Phase>().Skip(1).Select(k => "phase_" + k));
            foreach (var key in keys) Assert.True(Texts.English.ContainsKey(key), key);
        }

        [Theory]
        [InlineData("cards_not_allowed", "error_")]
        [InlineData("mana_burn", "note_")]
        [InlineData("vancouver", "mulligan_")]
        [InlineData("no_commander", "problem_")]
        public void Every_code_of_the_contract_has_a_text(string one, string prefix)
        {
            var line = Golden.Lines("server/openapi.yaml").Single(l => l.Contains("enum: [") && l.Contains(one));
            foreach (var code in line.Split('[')[1].Split(']')[0].Split(", ")) Assert.True(Texts.French.ContainsKey(prefix + code), code);
        }

        [Fact]
        public void The_words_of_a_player_are_shown_as_they_are()
        {
            var m = Golden.Model();
            var e = new Event { Actor = 1, Happened = new Happened { Kind = Happened.Types.Kind.Chat, Text = "{name} {zone}" } };
            Assert.Equal("Zoé : {name} {zone}", new Texts("fr").Tell(e, m));
        }

        [Theory]
        [InlineData("game")]
        [InlineData("horde")]
        public void Every_event_of_a_real_game_can_be_told(string file)
        {
            var m = new GameModel();
            var t = new Texts("fr");
            foreach (var message in Golden.Game(file))
            {
                if (message.Snapshot != null) m.Load(message.Snapshot);
                if (message.Event == null) continue;
                m.Apply(message.Event);
                var line = t.Tell(message.Event, m);
                Assert.DoesNotContain("{", line);
                Assert.DoesNotContain("horde_", line);
                Assert.StartsWith(m.Player(message.Event.Actor).Name, line);
            }
        }
    }
}
