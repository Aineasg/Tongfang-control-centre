// Asks the running vendor service which byte it sends the keyboard for each
// lighting effect. Its method bodies are scrambled on disk and only readable
// once the service itself runs, so calling them is the way to know the official
// values. Calls pure number-to-number methods only; touches no device.
using System;
using System.IO;
using System.Reflection;
using System.Runtime.Serialization;
using System.Threading;

namespace Hook
{
    static class Probe
    {
        const string Output = @"Z:\work\probe.log";
        // Long enough for the service to have unscrambled itself.
        const int StartDelayMilliseconds = 90000;

        public static void StartIfAsked()
        {
            if (!File.Exists(@"Z:\work\probe.flag")) return;
            var thread = new Thread(Run);
            thread.IsBackground = true;
            thread.Start();
        }

        static void Run()
        {
            Thread.Sleep(StartDelayMilliseconds);
            try
            {
                Assembly service = Assembly.Load("GCUService");
                Type effects = service.GetType("LightingModel.RGBKB_Effect", true);
                foreach (Type type in Loadable(service)) Translate(type, effects);
            }
            catch (Exception error) { File.AppendAllText(Output, error + "\r\n"); }
            File.AppendAllText(Output, "done\r\n");
        }

        // Some types need Windows parts the sandbox lacks; the rest still load.
        static Type[] Loadable(Assembly service)
        {
            try { return service.GetTypes(); }
            catch (ReflectionTypeLoadException error)
            {
                return Array.FindAll(error.Types, type => type != null);
            }
        }

        static void Translate(Type type, Type effects)
        {
            const BindingFlags Own = BindingFlags.Instance | BindingFlags.Public
                | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;
            MethodInfo method = type.GetMethod("Translate_ITE_EffectIndex", Own);
            if (method == null || type.IsAbstract) return;
            // No constructor runs, so no keyboard is opened.
            object instance = FormatterServices.GetUninitializedObject(type);
            foreach (object effect in Enum.GetValues(effects))
            {
                string answer;
                try { answer = method.Invoke(instance, new[] { effect }).ToString(); }
                catch (Exception error) { answer = "failed " + error.GetBaseException().Message; }
                File.AppendAllText(Output, type.FullName + " " + effect + " = " + answer + "\r\n");
            }
        }
    }
}
