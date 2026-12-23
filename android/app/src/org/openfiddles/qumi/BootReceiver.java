package org.openfiddles.qumi;
import android.content.*;
import android.os.Build;
/** After reboot she wakes again only if mom left background on. */
public class BootReceiver extends BroadcastReceiver {
    @Override public void onReceive(Context c, Intent i) {
        if (!Intent.ACTION_BOOT_COMPLETED.equals(i.getAction())) return;
        if (!QumiService.prefs(c).getBoolean("daemon_enabled", true)) return;
        Intent s = new Intent(c, QumiService.class);
        if (Build.VERSION.SDK_INT >= 26) c.startForegroundService(s);
        else c.startService(s);
    }
}
