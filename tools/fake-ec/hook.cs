// Wine has no ACPI WMI, so this redirects the vendor service's WMI calls to
// the fake EC driver. The service's own code still decides WHAT to send; only
// the last step is replaced. Loaded into the service inside the sandbox only.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Management;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Runtime.Serialization;
using System.Threading;

namespace Hook
{
    public class Manager : AppDomainManager
    {
        public override void InitializeNewDomain(AppDomainSetup setup)
        {
            try { Install(); Probe.StartIfAsked(); }
            catch (Exception error) { Log.Write(error.ToString()); }
        }

        static void Install()
        {
            // Errors the service swallows or obscures are written down in full.
            AppDomain.CurrentDomain.FirstChanceException += delegate(object sender,
                FirstChanceExceptionEventArgs raised)
            {
                Log.Write(raised.Exception.GetType().Name + ": " + raised.Exception.Message + "\r\n"
                    + new StackTrace());
            };

            // Wine cannot pass a WMI connection between threads. Saying "already
            // on a suitable thread" makes the library connect where it is used.
            Type helper = typeof(ManagementObject).Assembly.GetType("System.Management.MTAHelper", true);
            Redirect.Method(helper.GetMethod("IsNoContextMTA",
                BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic), "AlwaysYes");

            // Only Microsoft's library is redirected. Loading the protected
            // service early from here makes it fail to start.
            Type[] path = { typeof(string), typeof(string), typeof(ObjectGetOptions) };
            Redirect.Method(typeof(ManagementObject).GetConstructor(path), "SkipConnect");
            Redirect.Method(typeof(ManagementObject).GetMethod("InvokeMethod",
                new Type[] { typeof(string), typeof(object[]) }), "Invoke");
            Redirect.Method(typeof(ManagementEventWatcher).GetMethod("Start"), "NoEvents");

            // The other way to call a WMI method: fill a parameter object first.
            Redirect.Method(typeof(ManagementObject).GetMethod("GetMethodParameters",
                new Type[] { typeof(string) }), "NewParameters");
            Redirect.Method(typeof(ManagementObject).GetMethod("InvokeMethod", new Type[] {
                typeof(string), typeof(ManagementBaseObject), typeof(InvokeMethodOptions) }),
                "InvokeWithParameters");
            Redirect.Method(typeof(ManagementBaseObject).GetMethod("SetPropertyValue"), "SetValue");
            Redirect.Method(typeof(ManagementBaseObject).GetMethod("GetPropertyValue"), "GetValue");
            Redirect.Method(typeof(ManagementBaseObject).GetProperty("Item").GetSetMethod(), "SetValue");
            Redirect.Method(typeof(ManagementBaseObject).GetProperty("Item").GetGetMethod(), "GetValue");
            Log.Write("hooks installed");
        }
    }

    // The replacements. An instance method receives "this" as its first argument.
    public static class Replacements
    {
        public static void SkipConnect(object self, string scope, string path,
            ObjectGetOptions options) { }

        public static void NoEvents(object watcher) { }

        public static bool AlwaysYes() { return true; }

        // A parameter object is an empty shell; its values are kept here.
        static readonly ConditionalWeakTable<object, Dictionary<string, object>> values =
            new ConditionalWeakTable<object, Dictionary<string, object>>();

        public static ManagementBaseObject NewParameters(object instance, string method)
        {
            object shell = FormatterServices.GetUninitializedObject(typeof(ManagementBaseObject));
            GC.SuppressFinalize(shell);
            values.GetOrCreateValue(shell);
            return (ManagementBaseObject)shell;
        }

        public static void SetValue(object shell, string name, object value)
        {
            Dictionary<string, object> kept;
            if (values.TryGetValue(shell, out kept)) kept[name] = value;
            // A real Windows object: go the long way round, which is not redirected.
            else ((ManagementBaseObject)shell).Properties[name].Value = value;
        }

        public static object GetValue(object shell, string name)
        {
            Dictionary<string, object> kept;
            object value;
            if (!values.TryGetValue(shell, out kept))
                return ((ManagementBaseObject)shell).Properties[name].Value;
            if (kept.TryGetValue(name, out value))
            {
                Log.Write("read " + name + " -> " + value);
                return value;
            }
            Log.Write("unknown value asked for: " + name);
            return 0u;
        }

        public static ManagementBaseObject InvokeWithParameters(object instance, string method,
            ManagementBaseObject input, InvokeMethodOptions options)
        {
            object answer = Invoke(instance, method, new object[] { GetValue(input, "Data") });
            ManagementBaseObject output = NewParameters(instance, method);
            // WMI names the result "Return"; keep "Data" too in case that is read.
            SetValue(output, "Return", answer);
            SetValue(output, "Data", answer);
            return output;
        }

        // Answers as this laptop's own firmware does (DSDT, \_SB.AMW0.WMBC and
        // OEMG): bytes 4-5 are the operation, bytes 0-1 the address or argument.
        public static object Invoke(object instance, string method, object[] args)
        {
            ulong data = Convert.ToUInt64(args[0]);
            uint operation = (uint)(data >> 32) & 0xFFFF;
            uint address = (uint)(data & 0xFFFF);

            if (method != "GetSetULong")
            {
                Log.Write("unhandled WMI method " + method);
                return 0u;
            }
            if (operation == 0x0100) return FakeEc.Send(FakeEc.Read, address, 0);
            if (operation == 0x0000 || operation == 0x0001)
                return FakeEc.Send(FakeEc.Write, address, (uint)((data >> 16) & 0xFF));

            // Not an EC access: written into the log as OTHER in=operation,argument.
            FakeEc.Send(FakeEc.Note, operation, address);
            if (operation == 0x0400) return TjMaxCelsius;
            if (operation == 0x0500) return FeatureAnswer((uint)(data & 0xFF), (uint)data);
            return (uint)data; // the firmware hands the request back unchanged
        }

        const uint TjMaxCelsius = 100;

        static uint FeatureAnswer(uint request, uint unchanged)
        {
            if (request == 0x01 || request == 0x11 || request == 0x15) return 0xAA;
            if (request == 0x02 || request == 0x10 || request == 0x14) return 0xBB;
            if (request == 0x03 || request == 0x08) return 0x55;
            if (request == 0x13) return 0xAA; // the dGPU id check: not one of the listed ones
            return unchanged;
        }
    }

    static class Log
    {
        static readonly object gate = new object();
        [ThreadStatic] static bool writing;

        // Never lets logging raise (which would log again, for ever).
        public static void Write(string text)
        {
            if (writing) return;
            writing = true;
            try { lock (gate) File.AppendAllText(@"Z:\work\hook.log", text + "\r\n"); }
            catch (IOException) { }
            finally { writing = false; }
        }
    }

    static class FakeEc
    {
        public const uint Read = 0x9C40A488, Write = 0x9C40A48C;
        public const uint Note = 0x9C40AF00; // unused by the vendor: only logged

        [DllImport("kernel32.dll", CharSet = CharSet.Ansi)]
        static extern IntPtr CreateFile(string name, uint access, uint share, IntPtr security,
            uint creation, uint flags, IntPtr template);

        [DllImport("kernel32.dll")]
        static extern bool DeviceIoControl(IntPtr device, uint code, uint[] input, int inputSize,
            ref uint output, int outputSize, out int returned, IntPtr overlapped);

        static IntPtr device = new IntPtr(-1);
        static readonly object opening = new object();

        // Wine may still be loading the driver when the first request comes.
        static void Open()
        {
            lock (opening)
            {
                for (int attempt = 0; attempt < 300 && device == new IntPtr(-1); attempt++)
                {
                    device = CreateFile(@"\\.\ACPIDriver", 0xC0000000, 3, IntPtr.Zero, 3, 0,
                        IntPtr.Zero);
                    if (device == new IntPtr(-1)) Thread.Sleep(100);
                }
            }
        }

        public static uint Send(uint code, uint address, uint value)
        {
            uint output = 0;
            int returned;
            int size = code == Read ? 4 : 8;
            Open();
            if (!DeviceIoControl(device, code, new uint[] { address, value }, size,
                    ref output, 4, out returned, IntPtr.Zero))
                throw new IOException("the fake EC did not answer");
            return output;
        }
    }

    // Overwrites the start of a compiled method with a jump to a replacement.
    static class Redirect
    {
        [DllImport("kernel32.dll")]
        static extern bool VirtualProtect(IntPtr address, UIntPtr size, uint protect, out uint old);

        public static void Method(MethodBase original, string replacementName)
        {
            if (original == null) throw new MissingMethodException("for " + replacementName);
            IntPtr from = CompiledAddress(original);
            IntPtr to = CompiledAddress(typeof(Replacements).GetMethod(replacementName));

            byte[] jump = { 0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xE0 };  // mov rax,to; jmp rax
            BitConverter.GetBytes(to.ToInt64()).CopyTo(jump, 2);
            uint old;
            VirtualProtect(from, (UIntPtr)jump.Length, 0x40, out old);
            Marshal.Copy(jump, 0, from, jump.Length);
        }

        static IntPtr CompiledAddress(MethodBase method)
        {
            RuntimeHelpers.PrepareMethod(method.MethodHandle);
            IntPtr address = method.MethodHandle.GetFunctionPointer();
            // Follow the runtime's little "jmp" stubs to the real code.
            while (Marshal.ReadByte(address) == 0xE9)
                address = new IntPtr(address.ToInt64() + 5 + Marshal.ReadInt32(address, 1));
            return address;
        }
    }
}
