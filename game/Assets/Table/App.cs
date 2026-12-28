using System;
using System.Threading.Tasks;
using Mtg.Core;
using UnityEngine;
using UnityEngine.UIElements;

namespace Mtg.Table
{
    /// A full page of the game.
    public abstract class Screen
    {
        protected readonly App App;
        public readonly VisualElement Root = Ui.Column();
        protected Texts T => App.Texts;

        protected Screen(App app) => App = app;

        public virtual void Update() { }
        public virtual void Close() { }
    }

    /// Starts the game in whatever scene is open: everything is made by code.
    public sealed class App : MonoBehaviour
    {
        public ServerApi Api { get; private set; }
        public Texts Texts { get; private set; }
        public Pictures Pictures { get; private set; }
        public Camera Camera { get; private set; }
        public IPanel Panel => document.rootVisualElement.panel;

        UIDocument document;
        Screen screen;
        Label message;
        float messageUntil;

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
        static void Boot() => new GameObject("App").AddComponent<App>();

        void Awake()
        {
            Application.targetFrameRate = 60;
            UnityEngine.Screen.sleepTimeout = SleepTimeout.NeverSleep;
            Camera = Camera.main != null ? Camera.main : new GameObject("Camera").AddComponent<Camera>();
            Camera.clearFlags = CameraClearFlags.SolidColor;
            Camera.backgroundColor = new Color32(0x16, 0x24, 0x20, 0xff);
            Pictures = new Pictures(this);

            var settings = ScriptableObject.CreateInstance<PanelSettings>();
            settings.themeStyleSheet = Resources.Load<ThemeStyleSheet>("Theme");
            settings.scaleMode = PanelScaleMode.ScaleWithScreenSize;
            settings.referenceResolution = new Vector2Int(1280, 800);
            settings.match = 1;
            document = gameObject.AddComponent<UIDocument>();
            document.panelSettings = settings;

            var system = Application.systemLanguage == SystemLanguage.French ? "fr" : "en";
            Texts = new Texts(PlayerPrefs.GetString("language", system));
            Api = new ServerApi(PlayerPrefs.GetString("server", "https://localhost")) { Token = PlayerPrefs.GetString("token", null) };
            if (string.IsNullOrEmpty(Api.Token)) Show(new LoginScreen(this));
            else Show(new HomeScreen(this));
        }

        void Update()
        {
            screen?.Update();
            if (message != null && Time.unscaledTime > messageUntil) message.style.display = DisplayStyle.None;
        }

        void OnDestroy() => screen?.Close();

        public void Show(Screen next)
        {
            screen?.Close();
            screen = next;
            var root = document.rootVisualElement;
            root.Clear();
            root.pickingMode = PickingMode.Ignore;
            next.Root.StretchToParentSize();
            root.Add(next.Root);
            message = Ui.Text("");
            message.pickingMode = PickingMode.Ignore;
            Ui.Paint(message, Ui.Raised);
            message.style.position = Position.Absolute;
            message.style.bottom = 80;
            message.style.alignSelf = Align.Center;
            message.style.display = DisplayStyle.None;
            root.Add(message);
        }

        public void Say(string text)
        {
            message.text = text;
            message.style.display = DisplayStyle.Flex;
            messageUntil = Time.unscaledTime + 5;
        }

        public void SetServer(string url)
        {
            PlayerPrefs.SetString("server", url);
            Api = new ServerApi(url);
        }

        public void SaveSession()
        {
            PlayerPrefs.SetString("token", Api.Token ?? "");
            PlayerPrefs.Save();
        }

        public void LogOut()
        {
            Api.Token = null;
            SaveSession();
            Show(new LoginScreen(this));
        }

        public void SetLanguage(string language)
        {
            PlayerPrefs.SetString("language", language);
            Texts = new Texts(language);
        }

        /// Does something on the network, and tells why when it fails. What `work` does after an
        /// `await` is skipped by the caller's own check if the screen has changed.
        public async void Run(Func<Task> work)
        {
            try { await work(); }
            catch (ApiException e)
            {
                if (this == null) return;
                if (e.Code == "unauthorized") LogOut();
                Say(Texts["error_" + e.Code] + (e.Cards.Count > 0 ? " " + string.Join(", ", e.Cards) : ""));
            }
            catch (Exception e)
            {
                Debug.LogException(e);
                if (this != null) Say(Texts["error_internal"]);
            }
        }

        public bool IsShown(Screen s) => this != null && screen == s;
    }
}
