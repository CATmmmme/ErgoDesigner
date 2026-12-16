# 윈도 시험 공용(R0714) — `. $PSScriptRoot\win-find.ps1` : 프로세스의 맨 위 창·자식 창 목록(E::Of)과 껍데기 주 창 찾기(Find-Main).
# 주 창은 클래스 'Tauri Window' 로 찾는다.
Add-Type -TypeDefinition @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class E {
  [StructLayout(LayoutKind.Sequential)] public struct RC { public int L, T, R, B; }
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, P p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  static string Desc(IntPtr h) { var c = new StringBuilder(128); var t = new StringBuilder(128); GetClassName(h, c, 128); GetWindowText(h, t, 128); RC r; GetWindowRect(h, out r); return h.ToInt64() + "|" + c + "|" + t + "|vis=" + IsWindowVisible(h) + "|" + r.L + "," + r.T + "," + r.R + "," + r.B; }
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  // 이 프로세스의 맨 위 창 중 껍데기 주 창(클래스 'Tauri Window')의 손잡이
  public static IntPtr FindMain(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, x) => { uint p; GetWindowThreadProcessId(h, out p); var c = new StringBuilder(64); GetClassName(h, c, 64); if (p == pid && c.ToString() == "Tauri Window" && IsWindowVisible(h)) found = h; return true; }, IntPtr.Zero);
    return found;
  }
  public static List<string> Of(uint pid, bool children) {
    var l = new List<string>();
    EnumWindows((h, x) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) { l.Add("top " + Desc(h)); if (children) EnumChildWindows(h, (c, y) => { uint q; GetWindowThreadProcessId(c, out q); l.Add("  child(tid-own=" + (q == pid) + ") " + Desc(c)); return true; }, IntPtr.Zero); } return true; }, IntPtr.Zero);
    return l;
  }
}
"@
function Find-Main($p) {
  foreach ($i in 1..80) { Start-Sleep -Milliseconds 500; $h = [E]::FindMain([uint32]$p.Id); if ($h -ne [IntPtr]::Zero) { return $h } }
  return [IntPtr]::Zero
}
