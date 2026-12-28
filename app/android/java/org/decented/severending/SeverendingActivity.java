package org.decented.severending;

import android.app.NativeActivity;
import android.content.Intent;
import android.os.Bundle;
import android.view.WindowManager;

/**
 * NativeActivity, plus the two things native code cannot receive by itself: the answer to a Bluetooth
 * permission prompt, and a newer intent. It also hands itself to BtBridge, which needs an activity to ask.
 */
public class SeverendingActivity extends NativeActivity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        BtBridge.attach(this);
        super.onCreate(savedInstanceState);
        // The game is drawn for 60. On a 120 Hz screen frames would otherwise land unevenly and cost more heat.
        WindowManager.LayoutParams w = getWindow().getAttributes();
        w.preferredRefreshRate = 60f;
        getWindow().setAttributes(w);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        BtBridge.onPermissionsResult(this, requestCode, permissions, grantResults);
    }
}
