using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Google.Protobuf;
using Mtg.Core;
using Mtg.Protocol;
using Xunit;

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

        public static List<ServerMessage> Game()
        {
            var data = Bytes("game.frames");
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

        [Fact]
        public void A_whole_real_game_ends_in_the_state_the_server_has()
        {
            var m = new GameModel();
            var all = Golden.Game();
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

        [Fact]
        public void A_whole_game_always_has_places_with_distinct_keys()
        {
            var m = new GameModel();
            foreach (var message in Golden.Game())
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

        [Fact]
        public void Every_event_of_a_real_game_can_be_told()
        {
            var m = new GameModel();
            var t = new Texts("fr");
            foreach (var message in Golden.Game())
            {
                if (message.Snapshot != null) m.Load(message.Snapshot);
                if (message.Event == null) continue;
                m.Apply(message.Event);
                var line = t.Tell(message.Event, m);
                Assert.DoesNotContain("{", line);
                Assert.StartsWith(m.Player(message.Event.Actor).Name, line);
            }
        }
    }
}
