using System;
using System.Collections.Generic;
using System.Linq;
using Mtg.Core;
using Mtg.Protocol;
using UnityEngine;
using UnityEngine.UIElements;
using Button = UnityEngine.UIElements.Button;

namespace Mtg.Table
{
    /// A game: the table, and what can be done on it by touching. Everything works with one finger or
    /// one mouse button: touch a card for its actions, twice to tap it, or drag it.
    public sealed class TableScreen : Screen
    {
        static readonly Color selectedColor = new Color32(0xff, 0xd5, 0x4a, 0xff), attackColor = new Color32(0xe5, 0x4b, 0x4b, 0xff), blockColor = new Color32(0x4b, 0x9b, 0xe5, 0xff);

        readonly GameConnection connection;
        readonly Board board;
        readonly VisualElement top = Ui.Row(), bottom = Ui.Row(), side = Ui.Column(), panel = Ui.Column(), picture = Ui.Picture(300);
        readonly Label told = Ui.Text("", 16);
        readonly List<string> story = new List<string>();
        readonly HashSet<uint> toBottom = new HashSet<uint>();
        GameModel M => connection.Model;

        uint selected, attaching;
        string pictureShown;
        // The panel of a pile shows the cards of the moment, so it is made again after each event.
        Action openPanel;

        Vector2 pressedAt;
        Spot? pressed;
        bool dragging;
        uint lastTouched;
        float lastTouch;

        public TableScreen(App app, GameInfo game) : base(app)
        {
            board = new Board(app.Camera);
            Bar(top, 0.09f);
            Bar(bottom, 0.1f);
            var middle = Ui.Grow(Ui.Row(side, panel));
            middle.style.flexWrap = Wrap.NoWrap;
            middle.style.alignItems = Align.Stretch;
            middle.style.justifyContent = Justify.SpaceBetween;
            side.style.width = 300;
            side.Add(picture);
            Root.Add(top);
            Root.Add(middle);
            Root.Add(bottom);
            told.style.position = Position.Absolute;
            told.style.left = 12;
            told.style.bottom = Length.Percent(10.5f);
            Root.Add(told);
            picture.style.display = DisplayStyle.None;

            connection = new GameConnection(() => new WebSocket(), app.Api.Socket(game), app.Api.Token);
            connection.Loaded += () => Refresh(null);
            connection.Happened += Follow;
            connection.Changed += ShowBars;
            connection.Refused += e =>
            {
                app.Say(T["refused_" + e.Code]);
                Refresh(null);
            };
            connection.Start();
            ShowBars();
        }

        static void Bar(VisualElement bar, float part)
        {
            bar.style.height = Length.Percent(part * 100);
            bar.style.flexShrink = 0;
            bar.style.flexWrap = Wrap.NoWrap;
            bar.style.backgroundColor = Ui.Page;
            bar.pickingMode = PickingMode.Position;
        }

        public override void Close()
        {
            connection.Dispose();
            board.Destroy();
        }

        public override void Update()
        {
            connection.Update();
            board.Update();
            if (M.View != null) Touch();
        }

        void Send(Command c) => connection.Send(c);

        // ---- what the server tells ----

        void Follow(Protocol.Event e)
        {
            var t = Transition.Of(e, M);
            // A card keeps being the selected one when it changes zone.
            foreach (var same in t.Same)
                if (same.Value == "o" + selected && e.Actor == M.You) selected = uint.Parse(same.Key.Substring(1));
            if (e.Happened?.Kind != Happened.Types.Kind.Place)
            {
                story.Add(T.Tell(e, M));
                told.text = string.Join("\n", story.Skip(Math.Max(0, story.Count - 3)));
            }
            Refresh(t);
        }

        void Refresh(Transition by)
        {
            if (M.View == null) return;
            if (M.Find(selected) == null) selected = 0;
            toBottom.RemoveWhere(id => M.Find(id) == null);
            foreach (var (spot, visual) in board.Set(Layout.All(M), by)) Dress(spot, visual);
            ShowBars();
            ShowPicture();
            openPanel?.Invoke();
        }

        void Dress(Spot spot, CardVisual visual)
        {
            var o = spot.Id == 0 ? null : M.Find(spot.Id);
            var card = o?.Card;
            var below = "";
            if (spot.Count > 1) below = spot.Count.ToString();
            else if (o != null && o.Zone == Zone.Battlefield)
            {
                var parts = new List<string>();
                if (card != null && card.Power != "") parts.Add(card.Power + "/" + card.Toughness);
                parts.AddRange(o.Counters.OrderBy(c => c.Key).Select(c => $"{c.Key} x{c.Value}"));
                if (o.Damage > 0) parts.Add("-" + o.Damage);
                below = string.Join("  ", parts);
            }
            var outline = o == null ? Color.clear
                : o.Id == selected || toBottom.Contains(o.Id) ? selectedColor
                : o.Attacking != 0 ? attackColor
                : o.Blocking != 0 ? blockColor : Color.clear;
            visual.Show(card?.Name, Picture(o), below, outline, App.Pictures);
        }

        static string Picture(Protocol.Object o) => o?.Card == null ? null : o.Turned && o.Card.BackImage != "" ? o.Card.BackImage : o.Card.Image;

        // ---- touching the table ----

        void Touch()
        {
            var at = (Vector2)Input.mousePosition;
            if (Input.GetMouseButtonDown(0) && !OnUi(at))
            {
                var p = board.Under(at);
                pressed = Layout.At(board.Spots, p.x, p.z);
                (pressedAt, dragging) = (at, false);
                if (pressed == null) Select(0);
            }
            if (pressed == null) return;
            var spot = pressed.Value;
            var visual = board[spot.Key];
            // The card went away while the finger was on it.
            if (visual == null)
            {
                pressed = null;
                return;
            }
            var o = M.Find(spot.Id);
            if (!dragging && o != null && Own(o) && (at - pressedAt).magnitude > UnityEngine.Screen.height * 0.02f) dragging = true;
            if (Input.GetMouseButton(0))
            {
                if (dragging) visual.Held = board.Under(at) + Vector3.up * 0.6f;
                return;
            }
            pressed = null;
            visual.Held = null;
            if (dragging) Drop(o, board.Under(at));
            else Click(spot, o);
        }

        // Only the cards of the reader are dragged: those of the horde have the buttons.
        bool Own(Protocol.Object o) => o.Owner == M.You || o.Controller == M.You;

        bool OnUi(Vector2 at)
        {
            var p = RuntimePanelUtils.ScreenToPanel(App.Panel, new Vector2(at.x, UnityEngine.Screen.height - at.y));
            return App.Panel.Pick(p) != null;
        }

        void Drop(Protocol.Object o, Vector3 at)
        {
            var zone = Layout.ZoneAt(at.x, at.z);
            var (x, y) = Layout.ToField(at.x, at.z);
            if (zone != o.Zone) Send(CardActions.Move(o.Id, zone, x: x, y: y));
            else if (zone == Zone.Battlefield) Send(new Command { Place = new Protocol.Place { Id = o.Id, X = x, Y = y } });
        }

        void Click(Spot spot, Protocol.Object o)
        {
            if (attaching != 0)
            {
                if (o != null && o.Zone == Zone.Battlefield) Send(new Command { Attach = new Attach { Id = attaching, To = o.Id } });
                attaching = 0;
                ShowBars();
                return;
            }
            if (spot.Zone == Zone.Library)
            {
                if (spot.Seat == M.You) LibraryPanel();
                else if (M.Player(spot.Seat).Automatic) HordePanel(spot.Seat);
                return;
            }
            if (spot.Zone == Zone.Graveyard || spot.Zone == Zone.Exile)
            {
                PilePanel(spot.Seat, spot.Zone);
                return;
            }
            if (o == null) return;
            if (ChoosingBottom && o.Zone == Zone.Hand && o.Owner == M.You)
            {
                if (!toBottom.Remove(o.Id)) toBottom.Add(o.Id);
                Refresh(null);
                return;
            }
            var twice = o.Id == lastTouched && Time.unscaledTime - lastTouch < 0.4f;
            (lastTouched, lastTouch) = (o.Id, Time.unscaledTime);
            if (twice && o.Zone == Zone.Battlefield && M.Mine(o)) Send(CardActions.Tap(o));
            Select(o.Id);
        }

        void Select(uint id)
        {
            if (selected == id) return;
            selected = id;
            Refresh(null);
        }

        // ---- bars ----

        bool ChoosingBottom => !M.Me.Kept && M.Me.Mulligans > 0 && M.View.Mulligan == Protocol.Mulligan.London;

        void ShowBars()
        {
            if (M.View == null)
            {
                Ui.Clear(top, Ui.Button(T["leave"], Leave), Ui.Text(T["connecting"]));
                return;
            }
            Ui.Clear(top, Ui.Button(T["more"], MenuPanel));
            foreach (var p in M.View.Players.Where(p => p.Seat != M.You))
            {
                top.Add(About(p));
                // Only one side is shown opposite.
                if (p.Seat != M.Facing)
                    top.Add(Ui.Button(T["see"].Replace("{name}", p.Name), () =>
                    {
                        M.Facing = p.Seat;
                        Refresh(null);
                    }));
            }
            if (!connection.Online) top.Add(Ui.Text(T["offline"]));
            top.Add(Ui.Grow(new VisualElement { pickingMode = PickingMode.Ignore }));
            var turn = M.View.Turn;
            top.Add(Ui.Text(T["turn"].Replace("{turn}", turn.Number.ToString()).Replace("{name}", M.Player(turn.Active).Name)));
            foreach (Phase phase in Enum.GetValues(typeof(Phase)))
            {
                if (phase == Phase.Unspecified) continue;
                var b = Ui.Button(T["phase_" + phase], () => Send(new Command { SetPhase = new SetPhase { Phase = phase } }), phase == turn.Phase ? Ui.Accent : Ui.Raised);
                b.style.fontSize = 13;
                b.style.paddingLeft = b.style.paddingRight = 5;
                b.SetEnabled(M.MyTurn);
                top.Add(b);
            }

            bottom.Clear();
            bottom.Add(About(M.Me));
            if (M.View.Outcome.Finished)
            {
                var winner = M.View.Outcome.Winner;
                bottom.Add(Ui.Text(M.Won ? T["won"] : winner == 0 ? T["finished"] : T["lost"].Replace("{name}", M.Player(winner).Name), 24));
                bottom.Add(Ui.Button(T["leave"], Leave, Ui.Accent));
                return;
            }
            bottom.Add(Ui.Button("-", () => Life(-1)));
            bottom.Add(Ui.Button("+", () => Life(1)));
            if (attaching != 0)
            {
                bottom.Add(Ui.Text(T["pick_target"], 20));
                bottom.Add(Ui.Button(T["cancel"], () =>
                {
                    attaching = 0;
                    ShowBars();
                }));
                return;
            }
            if (!M.Me.Kept)
            {
                ShowMulligan();
                return;
            }
            if (selected != 0)
            {
                ShowActions();
                return;
            }
            bottom.Add(Ui.Grow(new VisualElement { pickingMode = PickingMode.Ignore }));
            bottom.Add(Ui.Button(T["draw"], () => Send(new Command { Draw = new Draw { Count = 1 } })));
            bottom.Add(Ui.Button(T["untap_all"], () => Send(new Command { UntapAll = new UntapAll() })));
            var damage = M.View.Turn.Phase == Phase.Damage ? M.Damage : 0;
            if (damage > 0) bottom.Add(Ui.Button(T["take_damage"].Replace("{n}", damage.ToString()), () => Life(-damage), Ui.Danger));
            bottom.Add(Ui.Button(T["pass"], () => Send(new Command { Pass = new Pass() }), M.MyTurn ? Ui.Raised : Ui.Accent));
            if (M.MyTurn) bottom.Add(Ui.Button(T["end_turn"], () => Send(new Command { EndTurn = new EndTurn() }), Ui.Accent));
        }

        void ShowMulligan()
        {
            var bottomCards = ChoosingBottom ? (int)M.Me.Mulligans : 0;
            if (bottomCards > 0) bottom.Add(Ui.Text(T["bottom_cards"].Replace("{n}", bottomCards.ToString())));
            var keep = Ui.Button(T["keep"], () =>
            {
                Send(new Command { Keep = new Keep { Bottom = { bottomCards > 0 ? toBottom : new HashSet<uint>() } } });
                toBottom.Clear();
            }, Ui.Accent);
            keep.SetEnabled(bottomCards == 0 || toBottom.Count == bottomCards);
            bottom.Add(keep);
            bottom.Add(Ui.Button(T["mulligan"], () => Send(new Command { TakeMulligan = new TakeMulligan() })));
        }

        void ShowActions()
        {
            var list = new ScrollView(ScrollViewMode.Horizontal);
            Ui.Grow(list);
            var o = M.Find(selected);
            foreach (var a in CardActions.For(M, selected))
                list.Add(Ui.Button(T[a.Key].Replace("{card}", M.Find(a.Target)?.Card?.Name ?? T["a_card"]), () => Send(a.Command)));
            if (o != null && o.Zone == Zone.Battlefield && M.Mine(o))
                list.Add(Ui.Button(T["attach"], () =>
                {
                    attaching = o.Id;
                    ShowBars();
                }));
            bottom.Add(list);
        }

        Label About(Player p)
        {
            var poison = p.Counters.TryGetValue("poison", out var n) ? $"  {T["poison"]} {n}" : "";
            var away = connection.Connected.Contains(p.Seat) ? "" : $" ({T["away"]})";
            // The life of the horde is its library.
            if (p.Automatic) return Ui.Text($"{p.Name}{away}\n{T["library"]} {M.Zone(p.Seat, Zone.Library).Count}", 16);
            return Ui.Text($"{p.Name}{away}: {p.Life}{poison}\n{T["hand"]} {M.Zone(p.Seat, Zone.Hand).Count}, {T["library"]} {M.Zone(p.Seat, Zone.Library).Count}", 16);
        }

        void Life(int delta) => Send(new Command { ChangeLife = new ChangeLife { Delta = delta } });

        void Leave() => App.Show(new HomeScreen(App));

        void ShowPicture()
        {
            var url = selected == 0 ? null : Picture(M.Find(selected));
            if (url == pictureShown) return;
            pictureShown = url;
            picture.style.display = DisplayStyle.None;
            App.Pictures.Get(url, t =>
            {
                if (pictureShown != url) return;
                Ui.SetPicture(picture, t);
                picture.style.display = DisplayStyle.Flex;
            });
        }

        // ---- panels, on the right ----

        void Open(Action build)
        {
            openPanel = () =>
            {
                panel.Clear();
                panel.style.width = 380;
                build();
            };
            openPanel();
        }

        void ClosePanel()
        {
            openPanel = null;
            panel.Clear();
            panel.style.width = 0;
        }

        ScrollView Page(string title)
        {
            var s = Ui.Paint(Ui.Grow(new ScrollView()), Ui.Page);
            s.Add(Ui.Row(Ui.Grow(Ui.Text(title, 22)), Ui.Button(T["close"], ClosePanel)));
            panel.Add(s);
            return s;
        }

        void PilePanel(uint seat, Zone zone) => Open(() => ShowCards(Page($"{M.Player(seat).Name}: {T["zone_" + zone]}"), M.Zone(seat, zone).Ids.Reverse()));

        void ShowCards(VisualElement page, IEnumerable<uint> ids)
        {
            var row = Ui.Row();
            foreach (var o in ids.Select(M.Find).Where(o => o != null))
            {
                var image = Ui.Picture(110);
                image.Add(Ui.Text(o.Card?.Name ?? "", 13));
                App.Pictures.Get(Picture(o), t =>
                {
                    image.Clear();
                    Ui.SetPicture(image, t);
                });
                var b = new Button(() => Select(o.Id)) { tooltip = o.Card?.Name };
                Ui.Pad(b, 3);
                b.style.backgroundColor = o.Id == selected ? selectedColor : Ui.Page;
                b.Add(image);
                row.Add(b);
            }
            page.Add(row);
        }

        void LibraryPanel() => Open(() =>
        {
            var page = Page(T["library"]);
            Button Do(string key, Command c, string n = "") => Ui.Button(T[key].Replace("{n}", n), () => Send(c.Clone()));
            page.Add(Ui.Row(
                Do("draw", new Command { Draw = new Draw { Count = 1 } }), Do("shuffle", new Command { Shuffle = new Shuffle() }),
                Do("look", new Command { Look = new Look { Count = 1 } }, "1"), Do("look", new Command { Look = new Look { Count = 3 } }, "3"),
                Do("look_all", new Command { Look = new Look() }), Do("mill", new Command { MoveTop = new MoveTop { Count = 1, To = Zone.Graveyard } }, "1"),
                Do("hide", new Command { Conceal = new Conceal() })));
            ShowCards(page, M.Zone(M.You, Zone.Library).Ids.Where(id => id != 0));
        });

        /// Damage dealt to the horde takes cards from its library. It counts its combat itself.
        void HordePanel(uint seat) => Open(() => Page(M.Player(seat).Name).Add(Ui.Row(new uint[] { 1, 2, 3, 5 }.Select(n => (VisualElement)Ui.Button(
            T["mill"].Replace("{n}", n.ToString()), () => Send(new Command { MoveTop = new MoveTop { Count = n, To = Zone.Graveyard, Seat = seat } }))).ToArray())));

        void MenuPanel()
        {
            openPanel = null;
            panel.Clear();
            panel.style.width = 380;
            var page = Page(T["more"]);
            var chat = Ui.Field(T["chat"]);
            chat.maxLength = 500;
            page.Add(chat);
            page.Add(Ui.Button(T["send"], () =>
            {
                if (string.IsNullOrWhiteSpace(chat.value)) return;
                Send(new Command { Chat = new Chat { Text = chat.value } });
                chat.value = "";
            }));
            Button Roll(string text, uint sides) => Ui.Button(text, () => Send(new Command { Roll = new Roll { Sides = sides, Count = 1 } }));
            page.Add(Ui.Row(Roll(T["coin"], 2), Roll(T["roll"].Replace("{n}", "6"), 6), Roll(T["roll"].Replace("{n}", "20"), 20)));
            Button Poison(string sign, int delta) => Ui.Button($"{T["poison"]} {sign}", () => Send(new Command { AddCounters = new AddCounters { Kind = "poison", Delta = delta } }));
            page.Add(Ui.Row(Poison("+1", 1), Poison("-1", -1), Ui.Button(T["random_discard"], () => Send(new Command { DiscardRandom = new DiscardRandom { Count = 1 } }))));

            var (name, type, size) = (Ui.Field(T["token_name"]), Ui.Field(T["token_type"], "Creature"), Ui.Field(T["token_size"], "1/1"));
            page.Add(name);
            page.Add(type);
            page.Add(size);
            page.Add(Ui.Button(T["token"], () =>
            {
                if (string.IsNullOrWhiteSpace(name.value)) return;
                var parts = size.value.Split('/');
                Send(new Command
                {
                    CreateToken = new CreateToken
                    {
                        Name = name.value, TypeLine = type.value, Power = parts[0].Trim(), Toughness = parts.Length > 1 ? parts[1].Trim() : "", Count = 1, X = 500, Y = 300,
                    },
                });
            }));
            page.Add(Ui.Text(string.Join("\n", story.Skip(Math.Max(0, story.Count - 40)).Reverse()), 14));
            page.Add(Ui.Row(Ui.Button(T["leave"], Leave), Ui.Button(T["concede"], () =>
            {
                Ui.Clear(panel, Ui.Paint(Ui.Column(Ui.Text(T["concede_sure"], 22), Ui.Row(
                    Ui.Button(T["yes"], () =>
                    {
                        Send(new Command { Concede = new Concede() });
                        ClosePanel();
                    }, Ui.Danger),
                    Ui.Button(T["no"], ClosePanel))), Ui.Page));
            }, Ui.Danger)));
        }
    }
}
