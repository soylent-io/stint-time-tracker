//! Calls the Java class `io.soylent.stint.Notices` (mobile/android), which
//! talks to `NotificationManager` and `AlarmManager`.

use jni::objects::{JClass, JClassLoader, JObject, JValue};
use jni::refs::LoaderContext;
use jni::{Env, jni_sig, jni_str};

use super::{Later, Permission};
use crate::android::{with_activity, with_context};

/// More than are ever scheduled.
const SLOTS: i32 = 16;

/// The class; only the app's own class loader knows it.
fn notices<'a>(env: &mut Env<'a>, context: &JObject) -> jni::errors::Result<JClass<'a>> {
    let loader = env
        .call_method(
            context,
            jni_str!("getClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?
        .l()?;
    let loader = env.cast_local::<JClassLoader>(loader)?;
    LoaderContext::Loader(&loader).load_class(env, jni_str!("io.soylent.stint.Notices"), true)
}

pub fn show(title: &str, body: &str) -> Result<(), String> {
    with_context(|env, context| {
        let class = notices(env, context)?;
        let (title, body) = (env.new_string(title)?, env.new_string(body)?);
        env.call_static_method(
            &class,
            jni_str!("show"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V"),
            &[context.into(), (&title).into(), (&body).into()],
        )?;
        Ok(())
    })
}

pub fn schedule(notices_: &[Later]) -> Result<(), String> {
    with_context(|env, context| {
        let class = notices(env, context)?;
        let mut used = 0;
        // A new alarm replaces the one in its slot.
        for (slot, n) in (0..SLOTS).zip(notices_) {
            let (title, body) = (env.new_string(&n.title)?, env.new_string(&n.body)?);
            let after = i64::try_from(n.after.as_millis()).unwrap_or(i64::MAX);
            env.call_static_method(
                &class,
                jni_str!("schedule"),
                jni_sig!("(Landroid/content/Context;IJLjava/lang/String;Ljava/lang/String;)V"),
                &[
                    context.into(),
                    JValue::Int(slot),
                    JValue::Long(after),
                    (&title).into(),
                    (&body).into(),
                ],
            )?;
            used = slot + 1;
        }
        env.call_static_method(
            &class,
            jni_str!("withdraw"),
            jni_sig!("(Landroid/content/Context;II)V"),
            &[context.into(), JValue::Int(used), JValue::Int(SLOTS)],
        )?;
        Ok(())
    })
}

pub fn permission(asked: bool) -> Result<Permission, String> {
    with_context(|env, context| {
        let class = notices(env, context)?;
        let mut is = |method| {
            env.call_static_method(
                &class,
                method,
                jni_sig!("(Landroid/content/Context;)Z"),
                &[context.into()],
            )?
            .z()
        };
        Ok(if is(jni_str!("enabled"))? {
            Permission::Granted
        } else if !asked && is(jni_str!("canAsk"))? {
            Permission::Unasked
        } else {
            Permission::Denied
        })
    })
}

pub fn request() -> Result<(), String> {
    with_activity(|env, activity| {
        let class = notices(env, activity)?;
        env.call_static_method(
            &class,
            jni_str!("ask"),
            jni_sig!("(Landroid/app/Activity;)V"),
            &[activity.into()],
        )?;
        Ok(())
    })
}
