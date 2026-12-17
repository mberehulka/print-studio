package com.mberehulka.printstudio;

import android.content.*;
import android.content.pm.PackageInstaller;
import android.widget.Toast;

/** Only reachable through the explicit PendingIntent passed to the installer. */
public final class InstallResult extends BroadcastReceiver {
    @Override public void onReceive(Context context, Intent result) {
        int status=result.getIntExtra(PackageInstaller.EXTRA_STATUS,PackageInstaller.STATUS_FAILURE);
        if(status==PackageInstaller.STATUS_PENDING_USER_ACTION){
            Intent confirm=result.getParcelableExtra(Intent.EXTRA_INTENT);
            if(confirm!=null){
                try {
                    context.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                    return;
                } catch(ActivityNotFoundException | SecurityException ignored) {}
            }
        }
        if(status!=PackageInstaller.STATUS_SUCCESS){
            String message=result.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
            Toast.makeText(context,message==null?"Print Studio update cancelled":message,Toast.LENGTH_LONG).show();
        }
    }
}
