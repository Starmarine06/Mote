# Finds the Mote window of one particular process. Process.MainWindowHandle can
# return a Windows overlay instead, and FindWindow could pick up another Mote.
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class MoteWindow {
  delegate bool Proc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Proc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static IntPtr Of(int process) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      var name = new StringBuilder(64); GetClassName(h, name, 64);
      if (p == process && name.ToString() == "MoteWindow") found = h;
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static bool Close(int process) { return PostMessage(Of(process), 0x10, IntPtr.Zero, IntPtr.Zero); }
}
'@
