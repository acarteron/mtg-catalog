using System.Linq;
using Mtg.Core;
using UnityEngine;

namespace Mtg.Table
{
    /// A hundred cards that never stop moving, to measure how smooth a tablet is.
    public sealed class DemoScreen : Screen
    {
        const int Count = 100;
        readonly Board board;
        readonly UnityEngine.UIElements.Label label = Ui.Text("", 24);
        float next, since, worst;
        int frames;

        public DemoScreen(App app) : base(app)
        {
            board = new Board(app.Camera);
            Root.Add(Ui.Row(Ui.Button(T["back"], () => app.Show(new LoginScreen(app))), label));
        }

        public override void Close() => board.Destroy();

        public override void Update()
        {
            board.Update();
            if (Time.unscaledTime > next)
            {
                next = Time.unscaledTime + 0.8f;
                var spots = Enumerable.Range(0, Count).Select(i => new Spot
                {
                    Key = "d" + i, X = Random.Range(-8f, 8f), Z = Random.Range(-5f, 5f), Scale = 1, Order = i,
                    FaceUp = Random.value > 0.3f, Tapped = Random.value > 0.7f, Zone = Random.value > 0.5f ? Protocol.Zone.Hand : Protocol.Zone.Battlefield,
                }).ToList();
                foreach (var (s, v) in board.Set(spots)) v.Show("Card " + s.Key, null, "2/2", s.Tapped ? Ui.Accent : Color.clear, App.Pictures);
            }
            frames++;
            worst = Mathf.Max(worst, Time.unscaledDeltaTime);
            if (Time.unscaledTime - since < 2) return;
            label.text = T["fps"].Replace("{n}", (frames / (Time.unscaledTime - since)).ToString("0")).Replace("{ms}", (worst * 1000).ToString("0"));
            (since, frames, worst) = (Time.unscaledTime, 0, 0);
        }
    }
}
