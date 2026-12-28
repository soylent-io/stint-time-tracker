//! Whether the user's clock shows 24 hours or 12 with AM/PM.
//!
//! Linux has no such setting: the locale's region decides there.

/// `true` for a 24-hour clock.
pub fn uses_24_hour_clock() -> bool {
    imp::uses_24_hour_clock()
}

/// A time pattern without an AM/PM marker shows 24 hours (ICU `a`,
/// Windows `t`).
pub fn pattern_is_24_hour(pattern: &str) -> bool {
    !pattern.contains(['a', 't'])
}

/// Regions whose locales default to a 12-hour clock.
const TWELVE_HOUR_REGIONS: &[&str] = &[
    "US", "CA", "AU", "NZ", "IN", "PH", "PK", "BD", "EG", "SA", "AE", "JO", "KW", "QA", "BH", "OM",
    "IQ", "SY", "LB", "MY", "CO", "SV", "HN", "NI", "PR", "KR", "TW", "IE",
];

/// Clock of a locale such as `en_US.UTF-8` or `en-GB` (24 hours when unknown).
pub fn locale_is_24_hour(locale: &str) -> bool {
    let base = locale.split(['.', '@']).next().unwrap_or_default();
    let region = base.split(['_', '-']).nth(1).unwrap_or_default();
    !TWELVE_HOUR_REGIONS.contains(&region.to_ascii_uppercase().as_str())
}

#[cfg(target_vendor = "apple")]
mod imp {
    use objc2_foundation_03::{NSDateFormatter, NSLocale, NSString};

    pub fn uses_24_hour_clock() -> bool {
        // "j" asks for the preferred hour format, honoring the user's 24-hour
        // setting.
        let pattern = NSDateFormatter::dateFormatFromTemplate_options_locale(
            &NSString::from_str("j"),
            0,
            Some(&NSLocale::autoupdatingCurrentLocale()),
        );
        pattern.is_none_or(|p| super::pattern_is_24_hour(&p.to_string()))
    }
}

#[cfg(windows)]
mod imp {
    #![allow(unsafe_code)]

    use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_STIMEFORMAT};

    pub fn uses_24_hour_clock() -> bool {
        let mut buf = [0u16; 80];
        // SAFETY: a null locale name means the user default; the buffer
        // length is passed.
        let len = unsafe {
            GetLocaleInfoEx(
                std::ptr::null(),
                LOCALE_STIMEFORMAT,
                buf.as_mut_ptr(),
                i32::try_from(buf.len()).unwrap_or(0),
            )
        };
        let len = usize::try_from(len).unwrap_or(0).saturating_sub(1);
        len == 0 || super::pattern_is_24_hour(&String::from_utf16_lossy(&buf[..len]))
    }
}

#[cfg(target_os = "android")]
mod imp {
    use jni::{jni_sig, jni_str};

    pub fn uses_24_hour_clock() -> bool {
        crate::android::with_context(|env, context| {
            env.call_static_method(
                jni_str!("android/text/format/DateFormat"),
                jni_str!("is24HourFormat"),
                jni_sig!("(Landroid/content/Context;)Z"),
                &[context.into()],
            )?
            .z()
        })
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "reading the clock format failed");
            true
        })
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn uses_24_hour_clock() -> bool {
        let locale = ["LC_ALL", "LC_TIME", "LANG"]
            .into_iter()
            .find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty()))
            .or_else(sys_locale::get_locale)
            .unwrap_or_default();
        super::locale_is_24_hour(&locale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert!(pattern_is_24_hour("HH"));
        assert!(pattern_is_24_hour("HH:mm:ss"));
        assert!(!pattern_is_24_hour("h a"));
        assert!(!pattern_is_24_hour("h:mm:ss tt"));
    }

    #[test]
    fn locales() {
        assert!(!locale_is_24_hour("en_US.UTF-8"));
        assert!(!locale_is_24_hour("en-AU"));
        assert!(locale_is_24_hour("en_GB.UTF-8"));
        assert!(locale_is_24_hour("de_DE@euro"));
        assert!(locale_is_24_hour("C"));
        assert!(locale_is_24_hour(""));
    }

    #[test]
    fn system_answers() {
        // Runs the OS query; the answer depends on the machine.
        let _ = uses_24_hour_clock();
    }
}
