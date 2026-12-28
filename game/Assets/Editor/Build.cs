using System;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Build.Reporting;
using UnityEditor.SceneManagement;

namespace Mtg.Editor
{
    /// Builds the game, from the menu "MTG" or with -executeMethod Mtg.Editor.Build.Linux.
    public static class Build
    {
        const string Scene = "Assets/Main.unity";

        [MenuItem("MTG/Build for Linux")]
        public static void Linux() => Player(BuildTarget.StandaloneLinux64, "Build/linux/mtg");

        [MenuItem("MTG/Build for Windows")]
        public static void Windows() => Player(BuildTarget.StandaloneWindows64, "Build/windows/mtg.exe");

        [MenuItem("MTG/Build for Android")]
        public static void Android()
        {
            PlayerSettings.SetApplicationIdentifier(NamedBuildTarget.Android, "re.chasam.mtg.game");
            PlayerSettings.SetScriptingBackend(NamedBuildTarget.Android, ScriptingImplementation.IL2CPP);
            PlayerSettings.Android.targetArchitectures = AndroidArchitecture.ARM64;
            PlayerSettings.Android.forceInternetPermission = true;
            Player(BuildTarget.Android, "Build/android/mtg.apk");
        }

        static void Player(BuildTarget target, string to)
        {
            PlayerSettings.productName = "MTG";
            PlayerSettings.defaultInterfaceOrientation = UIOrientation.AutoRotation;
            PlayerSettings.allowedAutorotateToPortrait = PlayerSettings.allowedAutorotateToPortraitUpsideDown = false;
            PlayerSettings.allowedAutorotateToLandscapeLeft = PlayerSettings.allowedAutorotateToLandscapeRight = true;
            // The scene is empty: the game makes everything when it starts.
            EditorSceneManager.SaveScene(EditorSceneManager.NewScene(NewSceneSetup.EmptyScene), Scene);
            var report = BuildPipeline.BuildPlayer(new BuildPlayerOptions { scenes = new[] { Scene }, target = target, locationPathName = to });
            if (report.summary.result != BuildResult.Succeeded) throw new Exception("the build failed: " + report.summary.result);
        }
    }
}
