using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;
using UnityEngine.UIElements;

namespace Mtg.Table
{
    /// The few pieces every screen is made of. What can be touched is at least 48 points high.
    public static class Ui
    {
        public static readonly Color Page = new Color32(0x12, 0x1a, 0x18, 0xff), Raised = new Color32(0x1f, 0x2d, 0x29, 0xff),
            Accent = new Color32(0x2f, 0x7d, 0x5b, 0xff), Danger = new Color32(0xa3, 0x3a, 0x3a, 0xff), Ink = new Color32(0xf2, 0xf5, 0xf3, 0xff);

        public static VisualElement Column(params VisualElement[] children) => Group(FlexDirection.Column, children);

        public static VisualElement Row(params VisualElement[] children)
        {
            var row = Group(FlexDirection.Row, children);
            row.style.alignItems = Align.Center;
            row.style.flexWrap = Wrap.Wrap;
            return row;
        }

        /// Lets touches through: only what is in it reacts.
        static VisualElement Group(FlexDirection direction, VisualElement[] children)
        {
            var g = new VisualElement { pickingMode = PickingMode.Ignore };
            g.style.flexDirection = direction;
            foreach (var c in children) g.Add(c);
            return g;
        }

        public static T Paint<T>(T e, Color color) where T : VisualElement
        {
            e.style.backgroundColor = color;
            Round(e, 8);
            Pad(e, 8);
            return e;
        }

        public static void Pad(VisualElement e, float n) =>
            e.style.paddingLeft = e.style.paddingRight = e.style.paddingTop = e.style.paddingBottom = n;

        static void Round(VisualElement e, float n) =>
            e.style.borderTopLeftRadius = e.style.borderTopRightRadius = e.style.borderBottomLeftRadius = e.style.borderBottomRightRadius = n;

        public static T Grow<T>(T e) where T : VisualElement
        {
            e.style.flexGrow = 1;
            e.style.flexShrink = 1;
            return e;
        }

        public static Label Text(string text, int size = 18)
        {
            // Names written by players must not be read as formatting.
            var l = new Label(text) { enableRichText = false, pickingMode = PickingMode.Ignore };
            l.style.color = Ink;
            l.style.fontSize = size;
            l.style.whiteSpace = WhiteSpace.Normal;
            return l;
        }

        public static Button Button(string text, Action act, Color? color = null)
        {
            var b = new Button(act) { text = text, enableRichText = false };
            b.style.minHeight = b.style.minWidth = 48;
            b.style.fontSize = 18;
            b.style.color = Ink;
            Paint(b, color ?? Raised);
            b.style.paddingLeft = b.style.paddingRight = 14;
            return b;
        }

        public static TextField Field(string label, string value = "", bool secret = false)
        {
            var f = new TextField(label) { value = value, isPasswordField = secret };
            f.style.fontSize = 18;
            f.style.minHeight = 48;
            f.labelElement.style.color = Ink;
            f.labelElement.style.minWidth = 190;
            return f;
        }

        /// A choice among things, each with a name.
        public static DropdownField Choice<T>(string label, IReadOnlyList<T> all, Func<T, string> name, Action<T> chosen, int index = 0)
        {
            // Two things of the same name must stay two choices.
            var names = new List<string>();
            foreach (var x in all)
            {
                var n = name(x);
                for (var i = 2; names.Contains(n); i++) n = $"{name(x)} ({i})";
                names.Add(n);
            }
            var d = new DropdownField(label, names, names.Count == 0 ? -1 : index);
            d.style.fontSize = 18;
            d.style.minHeight = 48;
            d.labelElement.style.color = Ink;
            d.labelElement.style.minWidth = 190;
            d.RegisterValueChangedCallback(e =>
            {
                var i = names.IndexOf(e.newValue);
                if (i >= 0) chosen(all[i]);
            });
            return d;
        }

        /// The page of a screen that covers the table.
        public static ScrollView Sheet(VisualElement root)
        {
            root.style.backgroundColor = Page;
            var s = Grow(new ScrollView());
            Pad(s, 20);
            root.Add(s);
            return s;
        }

        public static VisualElement Picture(float width)
        {
            var p = new VisualElement { pickingMode = PickingMode.Ignore };
            p.style.width = width;
            p.style.height = width * 1.4f;
            p.style.backgroundColor = Raised;
            Round(p, width * 0.045f);
            return p;
        }

        public static void SetPicture(VisualElement e, Texture2D t) => e.style.backgroundImage = new StyleBackground(t);

        public static void Clear(VisualElement e, params VisualElement[] children)
        {
            e.Clear();
            foreach (var c in children.Where(c => c != null)) e.Add(c);
        }
    }
}
