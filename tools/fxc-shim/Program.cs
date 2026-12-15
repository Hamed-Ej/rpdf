// fxc shim — a drop-in replacement for the Windows SDK's HLSL compiler.
//
// GPUI's D3D11 renderer compiles its shaders at build time with `fxc.exe`. That
// binary only ships in the Windows SDK. Windows itself, however, ships the same
// compiler as `d3dcompiler_47.dll`, so this shim implements the small subset of
// the `fxc` command line that GPUI's build script uses and calls `D3DCompile`.
//
// Supported arguments:
//   /nologo
//   /T <profile>        e.g. ps_4_1, vs_4_1
//   /E <entrypoint>
//   /Fo <output.cso>    (also accepted as /Fo<output.cso>)
//   /Od /Zi             debug: no optimization + debug info
//   /O3                 optimize aggressively
//   <input.hlsl>        must be the last argument
//
// Exit code 0 on success, 1 on a compile error.

using System.Runtime.InteropServices;

namespace FxcShim;

internal static class Program
{
    private const uint D3DCOMPILE_DEBUG = 0x1;
    private const uint D3DCOMPILE_SKIP_OPTIMIZATION = 0x4;
    private const uint D3DCOMPILE_OPTIMIZATION_LEVEL3 = 1u << 15;

    [DllImport("d3dcompiler_47.dll", CallingConvention = CallingConvention.StdCall, CharSet = CharSet.Ansi)]
    private static extern int D3DCompile(
        byte[] pSrcData,
        UIntPtr srcDataSize,
        string? pSourceName,
        IntPtr pDefines,
        IntPtr pInclude,
        string pEntrypoint,
        string pTarget,
        uint flags1,
        uint flags2,
        out IntPtr ppCode,
        out IntPtr ppErrorMsgs);

    [ComImport]
    [Guid("8BA5FB08-5195-40e2-AC58-0D989C3A0102")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ID3DBlob
    {
        [PreserveSig]
        IntPtr GetBufferPointer();

        [PreserveSig]
        UIntPtr GetBufferSize();
    }

    private static int Main(string[] args)
    {
        string? profile = null;
        string? entrypoint = null;
        string? output = null;
        string? input = null;
        var flags = 0u;

        for (var i = 0; i < args.Length; i++)
        {
            var arg = args[i];
            switch (arg)
            {
                case "/nologo":
                    break;
                case "/Od":
                    flags |= D3DCOMPILE_SKIP_OPTIMIZATION;
                    break;
                case "/Zi":
                    flags |= D3DCOMPILE_DEBUG;
                    break;
                case "/O3":
                    flags |= D3DCOMPILE_OPTIMIZATION_LEVEL3;
                    break;
                case "/T":
                    profile = ++i < args.Length ? args[i] : null;
                    break;
                case "/E":
                    entrypoint = ++i < args.Length ? args[i] : null;
                    break;
                case "/Fo":
                    output = ++i < args.Length ? args[i] : null;
                    break;
                default:
                    if (arg.StartsWith("/Fo", StringComparison.OrdinalIgnoreCase))
                    {
                        output = arg[3..];
                    }
                    else if (!arg.StartsWith('/'))
                    {
                        input = arg;
                    }
                    break;
            }
        }

        if (profile is null || entrypoint is null || output is null || input is null)
        {
            Console.Error.WriteLine("fxc shim: expected /T <profile> /E <entry> /Fo <out> <input>");
            return 1;
        }

        byte[] source;
        try
        {
            source = File.ReadAllBytes(input);
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"fxc shim: cannot read {input}: {ex.Message}");
            return 1;
        }

        var hr = D3DCompile(
            source,
            (UIntPtr)source.Length,
            input,
            IntPtr.Zero,
            IntPtr.Zero,
            entrypoint,
            profile,
            flags,
            0,
            out var code,
            out var errors);

        if (hr < 0)
        {
            if (errors != IntPtr.Zero)
            {
                Console.Error.WriteLine(BlobText(errors));
                Marshal.Release(errors);
            }

            Console.Error.WriteLine($"fxc shim: compiling {entrypoint} ({profile}) failed with HRESULT 0x{hr:X8}");
            if (code != IntPtr.Zero)
            {
                Marshal.Release(code);
            }

            return 1;
        }

        if (errors != IntPtr.Zero)
        {
            var warnings = BlobText(errors);
            if (warnings.Length > 0)
            {
                Console.Error.WriteLine(warnings);
            }
            Marshal.Release(errors);
        }

        try
        {
            var blob = (ID3DBlob)Marshal.GetObjectForIUnknown(code);
            var ptr = blob.GetBufferPointer();
            var size = checked((int)(ulong)blob.GetBufferSize());
            var bytes = new byte[size];
            Marshal.Copy(ptr, bytes, 0, size);
            File.WriteAllBytes(output, bytes);
            Marshal.ReleaseComObject(blob);
        }
        finally
        {
            Marshal.Release(code);
        }

        return 0;
    }

    private static string BlobText(IntPtr blobPtr)
    {
        var blob = (ID3DBlob)Marshal.GetObjectForIUnknown(blobPtr);
        try
        {
            var ptr = blob.GetBufferPointer();
            var size = checked((int)(ulong)blob.GetBufferSize());
            if (size <= 0)
            {
                return string.Empty;
            }
            var bytes = new byte[size];
            Marshal.Copy(ptr, bytes, 0, size);
            return System.Text.Encoding.UTF8.GetString(bytes).TrimEnd('\0');
        }
        finally
        {
            Marshal.ReleaseComObject(blob);
        }
    }
}
