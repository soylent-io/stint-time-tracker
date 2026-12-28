package io.soylent.stint;

import android.Manifest;
import android.app.Activity;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Build;

/**
 * Notifications, now and later. Called from Rust
 * (crates/tt-platform/src/notify/android.rs); the alarm of a later one starts
 * this receiver, also when the app does not run any more.
 */
public final class Notices extends BroadcastReceiver {
    private static final String CHANNEL = "timer";
    private static final String TITLE = "title";
    private static final String BODY = "body";
    /** One notification at a time: a newer one replaces it. */
    private static final int ID = 1;

    @Override
    public void onReceive(Context context, Intent intent) {
        show(context, intent.getStringExtra(TITLE), intent.getStringExtra(BODY));
    }

    static void show(Context context, String title, String body) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(
                CHANNEL, "Pomodoro and breaks", NotificationManager.IMPORTANCE_HIGH));
        Intent open = context.getPackageManager()
                .getLaunchIntentForPackage(context.getPackageName());
        manager.notify(ID, new Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_notice)
                .setContentTitle(title)
                .setContentText(body)
                .setContentIntent(PendingIntent.getActivity(
                        context, 0, open, PendingIntent.FLAG_IMMUTABLE))
                .setAutoCancel(true)
                .build());
    }

    /** Shows a notification in {@code after} milliseconds, instead of the one in this slot. */
    static void schedule(Context context, int slot, long after, String title, String body) {
        AlarmManager alarms = context.getSystemService(AlarmManager.class);
        Intent intent = new Intent(context, Notices.class)
                .putExtra(TITLE, title)
                .putExtra(BODY, body);
        PendingIntent alarm = PendingIntent.getBroadcast(context, slot, intent,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        long at = System.currentTimeMillis() + after;
        if (Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms()) {
            alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, alarm);
        } else {
            // Switched off by the user (Android 12): the system may be late.
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, alarm);
        }
    }

    /** Empties the slots from {@code used} on; without used ones the shown notification goes too. */
    static void withdraw(Context context, int used, int slots) {
        AlarmManager alarms = context.getSystemService(AlarmManager.class);
        for (int slot = used; slot < slots; slot++) {
            PendingIntent alarm = PendingIntent.getBroadcast(
                    context, slot, new Intent(context, Notices.class),
                    PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_NO_CREATE);
            if (alarm != null) {
                alarms.cancel(alarm);
                alarm.cancel();
            }
        }
        if (used == 0) {
            context.getSystemService(NotificationManager.class).cancel(ID);
        }
    }

    static boolean enabled(Context context) {
        return context.getSystemService(NotificationManager.class).areNotificationsEnabled();
    }

    /** Before Android 13 there is no question; the user can only switch them off. */
    static boolean canAsk(Context context) {
        return Build.VERSION.SDK_INT >= 33;
    }

    static void ask(Activity activity) {
        if (canAsk(activity)) {
            activity.runOnUiThread(() -> activity.requestPermissions(
                    new String[] {Manifest.permission.POST_NOTIFICATIONS}, 0));
        }
    }
}
