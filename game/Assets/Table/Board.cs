using System.Collections.Generic;
using System.Linq;
using Mtg.Core;
using UnityEngine;
using Object = UnityEngine.Object;

namespace Mtg.Table
{
    /// The cards on the table, and the camera above them.
    public sealed class Board
    {
        // Height of the bars above and below the table, in parts of the screen.
        const float Top = 0.09f, Bottom = 0.1f, Tilt = 10;

        readonly Dictionary<string, CardVisual> cards = new Dictionary<string, CardVisual>();
        readonly GameObject root = new GameObject("Board");
        readonly Camera camera;
        float aspect;

        public Board(Camera camera) => this.camera = camera;

        public IEnumerable<Spot> Spots => cards.Values.Select(c => c.Spot);
        public CardVisual this[string key] => cards.TryGetValue(key, out var c) ? c : null;

        public void Destroy()
        {
            Object.Destroy(root);
            camera.rect = new Rect(0, 0, 1, 1);
        }

        /// Brings the cards to their spots. Returns each card with its spot, to be dressed.
        public List<(Spot, CardVisual)> Set(IReadOnlyCollection<Spot> spots, Transition by = null)
        {
            var before = new Dictionary<string, CardVisual>(cards);
            cards.Clear();
            var all = new List<(Spot, CardVisual)>();
            foreach (var s in spots)
            {
                CardVisual v = null;
                if (by != null && by.Same.TryGetValue(s.Key, out var old)) before.Remove(old, out v);
                if (v == null) before.Remove(s.Key, out v);
                if (v == null)
                {
                    v = CardVisual.Create(root.transform);
                    if (by != null && by.From.TryGetValue(s.Key, out var from)) v.Go(from);
                }
                v.Go(s);
                cards[s.Key] = v;
                all.Add((s, v));
            }
            foreach (var gone in before)
                if (by != null && by.To.TryGetValue(gone.Key, out var to)) gone.Value.Leave(to);
                else Object.Destroy(gone.Value.gameObject);
            return all;
        }

        public void Update()
        {
            CardVisual.RefreshText();
            camera.rect = new Rect(0, Bottom, 1, 1 - Top - Bottom);
            if (Mathf.Approximately(aspect, camera.aspect)) return;
            aspect = camera.aspect;
            camera.fieldOfView = 30;
            var tan = Mathf.Tan(15 * Mathf.Deg2Rad);
            var distance = Mathf.Max(6.3f / tan, (Layout.HalfWidth + 0.3f) / (tan * aspect)) * 1.03f;
            camera.transform.rotation = Quaternion.Euler(90 - Tilt, 0, 0);
            camera.transform.position = -camera.transform.forward * distance;
        }

        /// The point of the table under a point of the screen.
        public Vector3 Under(Vector2 screen)
        {
            var ray = camera.ScreenPointToRay(screen);
            return ray.GetPoint(ray.origin.y / -ray.direction.y);
        }
    }
}
