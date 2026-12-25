package org.openfiddles.qumi;
import android.app.admin.DeviceAdminReceiver;
import android.content.Context;
import android.content.Intent;
import android.widget.Toast;

/** Optional device-admin stub, OFF unless the user activates it in
 *  system Settings from Qumi Settings (after a warning). Declares no
 *  destructive policies (see res/xml/device_admin_policies.xml): it
 *  exists so Qumi can be a device admin if her person chooses, e.g.
 *  to keep her from being uninstalled by accident. It never locks,
 *  wipes, or changes passwords. */
public class QumiDeviceAdminReceiver extends DeviceAdminReceiver {
    @Override public void onEnabled(Context c, Intent i) {
        Toast.makeText(c, "Qumi device admin on (no lock/wipe policies)", Toast.LENGTH_LONG).show();
    }
    @Override public void onDisabled(Context c, Intent i) {
        Toast.makeText(c, "Qumi device admin off", Toast.LENGTH_LONG).show();
    }
}
