using System;
using System.Collections;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Networking;

namespace Mtg.Table
{
    /// Pictures of the cards, each one downloaded once, a few at a time, and kept on the device.
    public sealed class Pictures
    {
        const int AtOnce = 6;
        readonly MonoBehaviour owner;
        readonly Dictionary<string, Texture2D> loaded = new Dictionary<string, Texture2D>();
        readonly Dictionary<string, Action<Texture2D>> wanted = new Dictionary<string, Action<Texture2D>>();
        readonly Queue<string> queue = new Queue<string>();
        readonly string folder = Application.temporaryCachePath + "/pictures";
        int running;

        public Pictures(MonoBehaviour owner)
        {
            this.owner = owner;
            System.IO.Directory.CreateDirectory(folder);
        }

        /// Calls `show` now or later. Never, if the picture cannot be loaded.
        public void Get(string url, Action<Texture2D> show)
        {
            if (string.IsNullOrEmpty(url)) return;
            if (loaded.TryGetValue(url, out var t))
            {
                show(t);
                return;
            }
            if (wanted.ContainsKey(url))
            {
                wanted[url] += show;
                return;
            }
            wanted[url] = show;
            queue.Enqueue(url);
            Next();
        }

        void Next()
        {
            while (running < AtOnce && queue.Count > 0)
            {
                running++;
                owner.StartCoroutine(Load(queue.Dequeue()));
            }
        }

        IEnumerator Load(string url)
        {
            var file = folder + "/" + Hash128.Compute(url);
            var kept = System.IO.File.Exists(file);
            using (var request = UnityWebRequest.Get(kept ? "file://" + file : url))
            {
                // The pictures of Scryfall want to know which app asks.
                if (!kept)
                {
                    request.SetRequestHeader("User-Agent", "mtg-catalog/1.0");
                    request.SetRequestHeader("Accept", "image/*");
                }
                yield return request.SendWebRequest();
                wanted.TryGetValue(url, out var show);
                wanted.Remove(url);
                if (request.result == UnityWebRequest.Result.Success)
                {
                    var t = new Texture2D(2, 2, TextureFormat.RGBA32, true);
                    if (t.LoadImage(request.downloadHandler.data, true))
                    {
                        t.wrapMode = TextureWrapMode.Clamp;
                        t.anisoLevel = 4;
                        loaded[url] = t;
                        if (!kept) Keep(file, request.downloadHandler.data);
                        show?.Invoke(t);
                    }
                    else
                    {
                        UnityEngine.Object.Destroy(t);
                        if (kept) System.IO.File.Delete(file);
                    }
                }
            }
            running--;
            Next();
        }

        static void Keep(string file, byte[] data)
        {
            try
            {
                // Never a half-written picture under its final name.
                System.IO.File.WriteAllBytes(file + ".part", data);
                System.IO.File.Move(file + ".part", file);
            }
            catch (System.IO.IOException e) { Debug.LogWarning("picture not kept: " + e.Message); }
        }
    }
}
