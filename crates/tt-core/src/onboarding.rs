//! First-run onboarding: when to show the welcome dialog.

/// Show the welcome dialog only on a first launch (never answered or closed)
/// with no account configured.
pub fn should_show(onboarding_done: bool, has_accounts: bool) -> bool {
    !onboarding_done && !has_accounts
}

#[cfg(test)]
mod tests {
    use super::should_show;

    #[test]
    fn decision_table() {
        // First launch, no accounts.
        assert!(should_show(false, false));
        // After skipping or choosing (any exit sets the flag).
        assert!(!should_show(true, false));
        // An account already exists (e.g. settings reset).
        assert!(!should_show(false, true));
        assert!(!should_show(true, true));
    }
}
