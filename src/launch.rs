//! Pure launch-mode selection so startup behavior can be checked without
//! starting a Windows window or tray thread.

pub fn settings_visible_from_args<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| arg.as_ref() == "--settings")
}

/// First manual run or the updater's restart. A background sign-in stays
/// quiet and leaves the announcement for the next visible Settings visit.
pub fn open_release_news(args: &[String], due: bool) -> bool {
    due && (waits_for_previous_copy(args)
        || !args
            .iter()
            .any(|arg| matches!(arg.as_str(), "--startup" | "--minimized")))
}

/// `--updated`: started by an update, so the old copy may still be exiting.
pub fn waits_for_previous_copy<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| arg.as_ref() == "--updated")
}

#[cfg(test)]
mod tests {
    use super::{settings_visible_from_args, waits_for_previous_copy};

    #[test]
    fn only_an_update_launch_waits_for_the_previous_copy() {
        assert!(waits_for_previous_copy(["--settings", "--updated"]));
        assert!(!waits_for_previous_copy(["--settings"]));
        assert!(!waits_for_previous_copy(std::iter::empty::<&str>()));
    }

    #[test]
    fn ordinary_launch_starts_quiet_and_settings_flag_opens_window() {
        assert!(!settings_visible_from_args(std::iter::empty::<&str>()));
        assert!(settings_visible_from_args(["--settings"]));
    }

    #[test]
    fn startup_and_minimized_keep_the_quiet_behavior() {
        assert!(!settings_visible_from_args(["--startup"]));
        assert!(!settings_visible_from_args(["--minimized"]));
    }

    #[test]
    fn explicit_settings_flag_wins_when_quiet_flags_are_also_present() {
        assert!(settings_visible_from_args(["--startup", "--settings"]));
        assert!(settings_visible_from_args(["--minimized", "--settings"]));
    }

    #[test]
    fn unrelated_arguments_do_not_open_settings() {
        assert!(!settings_visible_from_args(["--something-else"]));
    }
}

#[test]
fn news_opens_on_first_launch_or_update_but_not_every_sign_in() {
    assert!(open_release_news(&[], true));
    assert!(open_release_news(&["--updated".into()], true));
    assert!(!open_release_news(&[], false));
    assert!(!open_release_news(&["--updated".into()], false));
    assert!(!open_release_news(&["--startup".into()], true));
    assert!(!open_release_news(&["--minimized".into()], true));
}
