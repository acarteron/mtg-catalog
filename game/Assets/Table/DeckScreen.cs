using System;
using System.Collections.Generic;
using System.Linq;
using Mtg.Core;
using UnityEngine;
using UnityEngine.UIElements;

namespace Mtg.Table
{
    /// Builds a deck. Cards scanned with the phone in the same deck appear when it is opened again.
    public sealed class DeckScreen : Screen
    {
        static readonly string[] formats = { "casual", "standard", "pioneer", "modern", "legacy", "vintage", "pauper", "premodern", "oldschool", "commander", "duel" };
        static readonly string[] boards = { Boards.Main, Boards.Side, Boards.Maybe, Boards.Commander };

        readonly VisualElement results = Ui.Column(), cards = Ui.Column(), problems = Ui.Column();
        readonly Label state = Ui.Text("", 16);
        readonly TextField name, search;
        DeckDraft draft;
        string board = Boards.Main;
        float searchAt = float.MaxValue;
        int searches;
        bool sureToLeave;

        public DeckScreen(App app, Deck deck) : base(app)
        {
            Root.style.backgroundColor = Ui.Page;
            Ui.Pad(Root, 16);
            draft = new DeckDraft(deck);
            name = Ui.Field(T["deck_name"], deck.Name);
            name.maxLength = 100;
            name.RegisterValueChangedCallback(_ => Rename(draft.Format));
            search = Ui.Field(T["search_card"]);
            search.RegisterValueChangedCallback(_ => searchAt = Time.unscaledTime + 0.3f);

            Root.Add(Ui.Row(Ui.Button(T["back"], Leave), Ui.Grow(name),
                Ui.Choice(T["format"], formats, f => f, Rename, Math.Max(0, Array.IndexOf(formats, deck.Format))),
                Ui.Button(T["import"], Import), Ui.Button(T["save"], Save, Ui.Accent)));
            Root.Add(state);
            var left = Ui.Grow(new ScrollView());
            left.Add(Ui.Choice("", boards, b => T["board_" + b], b => board = b));
            left.Add(search);
            left.Add(results);
            var right = Ui.Grow(new ScrollView());
            right.Add(problems);
            right.Add(cards);
            foreach (var side in new[] { left, right }) side.style.flexBasis = 0;
            var both = Ui.Grow(Ui.Row(left, right));
            both.style.alignItems = Align.Stretch;
            both.style.flexWrap = Wrap.NoWrap;
            Root.Add(both);
            ShowProblems(deck);
            ShowCards();
        }

        public override void Update()
        {
            if (Time.unscaledTime < searchAt) return;
            searchAt = float.MaxValue;
            var text = search.value.Trim();
            var mine = ++searches;
            if (text.Length < 2)
            {
                results.Clear();
                return;
            }
            App.Run(async () =>
            {
                var found = await App.Api.Search(text);
                // An answer to an older question may come last.
                if (mine != searches) return;
                Ui.Clear(results, found.Select(c => Line(c.Image, c.Name, c.TypeLine, null, Ui.Button("+", () =>
                    Change(new CardInfo { ScryfallId = c.ScryfallId, Name = c.Name, TypeLine = c.TypeLine, ManaCost = c.ManaCost, Images = new Images { Small = c.Image } }, board, 1), Ui.Accent))).ToArray());
            });
        }

        void Rename(string format)
        {
            draft.Rename(name.value, format);
            ShowState();
        }

        void Change(CardInfo card, string to, int delta)
        {
            draft.Change(card, to, delta);
            ShowCards();
        }

        void ShowState() => state.text = $"{T["board_main"]} {draft.Count(Boards.Main) + draft.Count(Boards.Commander)}" +
            $"   {T["board_side"]} {draft.Count(Boards.Side)}   {(draft.Changed ? T["unsaved"] : "")}";

        void ShowCards()
        {
            ShowState();
            cards.Clear();
            foreach (var b in boards.Where(b => draft.Count(b) > 0))
            {
                cards.Add(Ui.Text($"{T["board_" + b]} ({draft.Count(b)})", 22));
                foreach (var line in draft.Cards.Where(c => c.Board == b).OrderBy(c => c.Card?.Shown))
                {
                    var card = line.Card ?? new CardInfo { ScryfallId = line.ScryfallId, Name = T["withdrawn"] };
                    cards.Add(Line(Small(card), card.Shown, card.TypeLine, line.Quantity.ToString(),
                        Ui.Button("-", () => Change(card, b, -1)), Ui.Button("+", () => Change(card, b, 1))));
                }
            }
        }

        static string Small(CardInfo c) => c.Images?.Small ?? c.Faces?.FirstOrDefault()?.Images?.Small;

        VisualElement Line(string picture, string title, string type, string count, params Button[] buttons)
        {
            var image = Ui.Picture(56);
            App.Pictures.Get(picture, t => Ui.SetPicture(image, t));
            var text = Ui.Grow(Ui.Column(Ui.Text(title), Ui.Text(type ?? "", 14)));
            text.style.marginLeft = 10;
            var line = Ui.Row(image, text);
            line.style.flexWrap = Wrap.NoWrap;
            line.style.marginBottom = 6;
            line.Add(buttons[0]);
            if (count != null)
            {
                var n = Ui.Text(count, 22);
                n.style.minWidth = 36;
                n.style.unityTextAlign = TextAnchor.MiddleCenter;
                line.Add(n);
            }
            foreach (var b in buttons.Skip(1)) line.Add(b);
            return line;
        }

        void ShowProblems(Deck deck)
        {
            var found = deck.Problems ?? new List<DeckProblem>();
            var names = deck.Cards.Where(c => c.Card != null).GroupBy(c => c.ScryfallId).ToDictionary(g => g.Key, g => g.First().Card.Shown);
            var lines = found.Select(p => T["problem_" + p.Code].Replace("{n}", p.Count.ToString()).Replace("{limit}", p.Limit.ToString())
                .Replace("{card}", p.ScryfallId != null && names.TryGetValue(p.ScryfallId, out var n) ? n : ""));
            Ui.Clear(problems, lines.DefaultIfEmpty(T["no_problem"]).Select(l => (VisualElement)Ui.Text(l, 16)).ToArray());
        }

        void Save() => App.Run(async () =>
        {
            // Nothing can be touched meanwhile, so nothing can be lost.
            Root.SetEnabled(false);
            try
            {
                var saved = await App.Api.SaveDeck(draft);
                draft = new DeckDraft(saved);
                ShowProblems(saved);
                ShowCards();
                App.Say(T["saved"]);
            }
            finally { Root.SetEnabled(true); }
        });

        void Leave()
        {
            if (draft.Changed && !sureToLeave)
            {
                sureToLeave = true;
                App.Say(T["unsaved"]);
                Root.Insert(1, Ui.Row(Ui.Button(T["leave_unsaved"], Leave, Ui.Danger)));
                return;
            }
            App.Show(new HomeScreen(App));
        }

        void Import()
        {
            var text = Ui.Field("");
            text.multiline = true;
            text.style.minHeight = 160;
            Ui.Clear(results, Ui.Text(T["import_hint"], 16), text, Ui.Row(Ui.Button(T["import"], () => App.Run(async () =>
            {
                var list = await App.Api.ImportDeck(text.value, T.Language);
                foreach (var c in list.Cards.Where(c => c.Card != null)) draft.Change(c.Card, c.Board, c.Quantity);
                ShowCards();
                Ui.Clear(results, list.Unknown.Count == 0 ? null : Ui.Text(T["unknown_lines"] + "\n" + string.Join("\n", list.Unknown), 16));
            }), Ui.Accent)));
        }
    }
}
