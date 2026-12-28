//! Opening links in the user's browser.

use std::io;

/// Opens `url` in the default browser without waiting for it. On iOS only
/// from the main thread.
pub fn open(url: &str) -> io::Result<()> {
    imp::open(url)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod imp {
    pub fn open(url: &str) -> std::io::Result<()> {
        open::that_detached(url)
    }
}

#[cfg(target_os = "ios")]
mod imp {
    #![allow(unsafe_code)]

    use std::io;

    use objc2_06::MainThreadMarker;
    use objc2_foundation_03::{NSDictionary, NSString, NSURL};
    use objc2_ui_kit::UIApplication;

    pub fn open(url: &str) -> io::Result<()> {
        let main = MainThreadMarker::new()
            .ok_or_else(|| io::Error::other("not called from the main thread"))?;
        let url = NSURL::URLWithString(&NSString::from_str(url))
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        // SAFETY: an empty dictionary has no value of a wrong type.
        unsafe {
            UIApplication::sharedApplication(main).openURL_options_completionHandler(
                &url,
                &NSDictionary::new(),
                None,
            );
        }
        Ok(())
    }
}

#[cfg(target_os = "android")]
mod imp {
    use std::io;

    use jni::{jni_sig, jni_str};

    /// `Intent.FLAG_ACTIVITY_NEW_TASK`, required outside an activity.
    const NEW_TASK: i32 = 0x1000_0000;

    pub fn open(url: &str) -> io::Result<()> {
        crate::android::with_context(|env, context| {
            let url = env.new_string(url)?;
            let uri = env
                .call_static_method(
                    jni_str!("android/net/Uri"),
                    jni_str!("parse"),
                    jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                    &[(&url).into()],
                )?
                .l()?;
            let action = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[(&action).into(), (&uri).into()],
            )?;
            env.call_method(
                &intent,
                jni_str!("addFlags"),
                jni_sig!("(I)Landroid/content/Intent;"),
                &[NEW_TASK.into()],
            )?;
            env.call_method(
                context,
                jni_str!("startActivity"),
                jni_sig!("(Landroid/content/Intent;)V"),
                &[(&intent).into()],
            )?;
            Ok(())
        })
        .map_err(io::Error::other)
    }
}
