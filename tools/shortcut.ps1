# Puts Rustify into the Start menu. The shortcut carries the name "Rustify" by which Windows knows the media card and the taskbar button.
# powershell -NoProfile -ExecutionPolicy Bypass -File tools\shortcut.ps1
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Runtime.InteropServices.ComTypes; using System.Text;
[ComImport, Guid("00021401-0000-0000-C000-000000000046")] class Link {}
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("000214F9-0000-0000-C000-000000000046")]
interface IShellLinkW { void GetPath(StringBuilder f, int n, IntPtr d, uint g); void GetIDList(out IntPtr l); void SetIDList(IntPtr l); void GetDescription(StringBuilder s, int n); void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string s);
  void GetWorkingDirectory(StringBuilder s, int n); void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string s); void GetArguments(StringBuilder s, int n); void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string s); void GetHotkey(out short h); void SetHotkey(short h);
  void GetShowCmd(out int c); void SetShowCmd(int c); void GetIconLocation(StringBuilder s, int n, out int i); void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string s, int i); void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string s, uint r); void Resolve(IntPtr w, uint f); void SetPath([MarshalAs(UnmanagedType.LPWStr)] string s); }
[StructLayout(LayoutKind.Sequential, Pack = 4)] struct Key { public Guid Id; public uint Number; }
[StructLayout(LayoutKind.Sequential)] struct Value { public ushort Type, a, b, c; public IntPtr Text; public IntPtr d; }
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99")]
interface IPropertyStore { void GetCount(out uint n); void GetAt(uint i, out Key k); void GetValue(ref Key k, out Value v); void SetValue(ref Key k, ref Value v); void Commit(); }
public static class Shortcut { public static void Make(string file, string program, string folder, string id) {
  var link = (IShellLinkW)new Link(); link.SetPath(program); link.SetWorkingDirectory(folder); link.SetDescription("Музыка из Spotify");
  var key = new Key { Id = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), Number = 5 }; var value = new Value { Type = 31, Text = Marshal.StringToCoTaskMemUni(id) };
  ((IPropertyStore)link).SetValue(ref key, ref value); ((IPropertyStore)link).Commit(); ((IPersistFile)link).Save(file, true); Marshal.FreeCoTaskMem(value.Text); } }
'@
$folder = Split-Path $PSScriptRoot
[Shortcut]::Make("$([Environment]::GetFolderPath('Programs'))\Rustify.lnk", "$folder\Rustify.exe", $folder, 'Rustify')
"Ярлык готов: Пуск, Rustify"
