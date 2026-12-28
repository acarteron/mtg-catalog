using Mtg.Core;
using UnityEngine;

namespace Mtg.Table
{
    /// A card on the table: glides to its spot, turns when tapped, flips when turned over.
    public sealed class CardVisual : MonoBehaviour
    {
        static readonly int mainTex = Shader.PropertyToID("_MainTex"), edge = Shader.PropertyToID("_Edge"), tint = Shader.PropertyToID("_Tint");
        static Mesh quad;
        static Material cardMaterial, textMaterial;
        static Font font;
        static Texture2D back, blank;

        MeshRenderer front;
        TextMesh title, badge;
        MaterialPropertyBlock block;
        string picture;
        bool placed, leaving, faceUp;
        float lift, spin;

        public Spot Spot { get; private set; }
        /// Follows the finger instead of its spot.
        public Vector3? Held { get; set; }

        public static CardVisual Create(Transform parent)
        {
            Prepare();
            var v = new GameObject("Card").AddComponent<CardVisual>();
            v.transform.SetParent(parent, false);
            v.block = new MaterialPropertyBlock();
            v.front = v.Side("Front", Quaternion.identity);
            v.Side("Back", Quaternion.Euler(0, 0, 180)).SetPropertyBlock(With(back));
            v.title = v.Words(0.42f, 0.055f, TextAnchor.UpperCenter);
            v.badge = v.Words(-0.44f, 0.075f, TextAnchor.LowerCenter);
            v.Paint(null, Color.clear);
            return v;
        }

        static MaterialPropertyBlock With(Texture t)
        {
            var b = new MaterialPropertyBlock();
            b.SetTexture(mainTex, t);
            b.SetColor(tint, Color.white);
            b.SetColor(edge, Color.clear);
            return b;
        }

        static void Prepare()
        {
            if (quad != null) return;
            const float h = Layout.Ratio / 2;
            quad = new Mesh
            {
                vertices = new[] { new Vector3(-0.5f, 0, -h), new Vector3(-0.5f, 0, h), new Vector3(0.5f, 0, h), new Vector3(0.5f, 0, -h) },
                uv = new[] { new Vector2(0, 0), new Vector2(0, 1), new Vector2(1, 1), new Vector2(1, 0) },
                triangles = new[] { 0, 1, 2, 0, 2, 3 },
            };
            quad.RecalculateBounds();
            cardMaterial = new Material(Resources.Load<Shader>("Card"));
            textMaterial = new Material(Resources.Load<Shader>("CardText"));
            font = Resources.GetBuiltinResource<Font>("LegacyRuntime.ttf");
            blank = Flat(new Color32(0x4a, 0x53, 0x4f, 0xff), new Color32(0x4a, 0x53, 0x4f, 0xff));
            back = Flat(new Color32(0x5b, 0x3a, 0x24, 0xff), new Color32(0x7a, 0x52, 0x33, 0xff));
        }

        /// A plain drawing of our own, with a lighter diamond.
        static Texture2D Flat(Color32 dark, Color32 light)
        {
            const int w = 50, h = 70;
            var t = new Texture2D(w, h);
            for (var y = 0; y < h; y++)
                for (var x = 0; x < w; x++)
                    t.SetPixel(x, y, Mathf.Abs(x - w / 2f) / w + Mathf.Abs(y - h / 2f) / h < 0.33f ? light : dark);
            t.Apply();
            return t;
        }

        MeshRenderer Side(string name, Quaternion rotation)
        {
            var side = new GameObject(name);
            side.transform.SetParent(transform, false);
            side.transform.localRotation = rotation;
            side.AddComponent<MeshFilter>().sharedMesh = quad;
            var r = side.AddComponent<MeshRenderer>();
            r.sharedMaterial = cardMaterial;
            return r;
        }

        TextMesh Words(float z, float size, TextAnchor anchor)
        {
            var o = new GameObject("Text");
            o.transform.SetParent(transform, false);
            o.transform.localPosition = new Vector3(0, 0.002f, z * Layout.Ratio);
            o.transform.localRotation = Quaternion.Euler(90, 0, 0);
            var t = o.AddComponent<TextMesh>();
            (t.font, t.fontSize, t.characterSize, t.anchor, t.richText) = (font, 48, size / 3, anchor, false);
            o.GetComponent<MeshRenderer>().sharedMaterial = textMaterial;
            return t;
        }

        /// The picture of the letters changes when new ones are needed. Called once per frame.
        public static void RefreshText()
        {
            if (font != null) textMaterial.mainTexture = font.material.mainTexture;
        }

        void Paint(Texture t, Color outline)
        {
            if (t != null) block.SetTexture(mainTex, t);
            else if (picture == null) block.SetTexture(mainTex, blank);
            block.SetColor(tint, Color.white);
            block.SetColor(edge, outline);
            front.SetPropertyBlock(block);
        }

        public void Show(string name, string url, string below, Color outline, Pictures pictures)
        {
            badge.text = below;
            if (url != picture)
            {
                picture = string.IsNullOrEmpty(url) ? null : url;
                block.SetTexture(mainTex, blank);
                title.text = Fold(name);
                if (picture != null)
                    pictures.Get(picture, t =>
                    {
                        if (this == null || picture != url) return;
                        title.text = "";
                        block.SetTexture(mainTex, t);
                        front.SetPropertyBlock(block);
                    });
            }
            else if (picture == null) title.text = Fold(name);
            Paint(null, outline);
        }

        static string Fold(string name)
        {
            var text = "";
            var line = 0;
            foreach (var word in (name ?? "").Split(' '))
            {
                if (line > 0 && line + word.Length > 13) (text, line) = (text + "\n", 0);
                else if (line > 0) text += " ";
                text += word;
                line += word.Length + 1;
            }
            return text;
        }

        /// The first call puts the card there at once.
        public void Go(Spot spot)
        {
            if (placed && spot.Zone != Spot.Zone) lift = 0.8f;
            Spot = spot;
            faceUp = spot.FaceUp;
            if (placed) return;
            placed = true;
            transform.localPosition = Target();
            transform.localScale = Vector3.one * spot.Scale;
            spin = faceUp ? 0 : 180;
            Turn();
        }

        /// Goes to a spot and disappears there.
        public void Leave(Spot spot)
        {
            Go(spot);
            leaving = true;
        }

        Vector3 Target() => new Vector3(Spot.X, 0.02f + Spot.Order * 0.005f, Spot.Z);

        void Turn() => transform.localRotation = Quaternion.Euler(0, angle, 0) * Quaternion.Euler(0, 0, spin);

        float angle;

        void Update()
        {
            var speed = 1 - Mathf.Exp(-11 * Time.deltaTime);
            lift = Mathf.Lerp(lift, 0, speed * 0.6f);
            var target = (Held ?? Target()) + Vector3.up * lift;
            transform.localPosition = Vector3.Lerp(transform.localPosition, target, Held == null ? speed : 1);
            transform.localScale = Vector3.Lerp(transform.localScale, Vector3.one * Spot.Scale, speed);
            angle = Mathf.Lerp(angle, Spot.Tapped ? 90 : 0, speed);
            spin = Mathf.Lerp(spin, faceUp ? 0 : 180, speed);
            Turn();
            if (leaving && (transform.localPosition - Target()).sqrMagnitude < 0.02f) Destroy(gameObject);
        }
    }
}
