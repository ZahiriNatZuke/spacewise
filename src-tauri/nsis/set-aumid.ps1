# Sets System.AppUserModel.ID on a .lnk (toasts of the CLI, REQ-069). Stock COM, no plugins.
param([Parameter(Mandatory = $true)][string]$Lnk, [Parameter(Mandatory = $true)][string]$Id)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
[ComImport,Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] public interface IPropertyStore { uint GetCount(out uint c); uint GetAt(uint i,out PK k); uint GetValue(ref PK k,out PV v); uint SetValue(ref PK k,ref PV v); uint Commit(); }
[StructLayout(LayoutKind.Sequential,Pack=4)] public struct PK { public Guid fmt; public uint pid; }
[StructLayout(LayoutKind.Explicit)] public struct PV { [FieldOffset(0)] public ushort vt; [FieldOffset(8)] public IntPtr p; }
[ComImport,Guid("00021401-0000-0000-C000-000000000046")] public class ShellLink {}
[ComImport,Guid("0000010b-0000-0000-C000-000000000046"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] public interface IPersistFile { void GetClassID(out Guid g); [PreserveSig] int IsDirty(); void Load([MarshalAs(UnmanagedType.LPWStr)] string f,uint m); void Save([MarshalAs(UnmanagedType.LPWStr)] string f,bool r); }
public static class Aumid { public static void Set(string lnk,string id){ var l=new ShellLink(); ((IPersistFile)l).Load(lnk,2); var ps=(IPropertyStore)l; var k=new PK{fmt=new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"),pid=5}; var v=new PV{vt=31,p=Marshal.StringToCoTaskMemUni(id)}; ps.SetValue(ref k,ref v); ps.Commit(); ((IPersistFile)l).Save(lnk,true); } }
"@
[Aumid]::Set($Lnk, $Id)
