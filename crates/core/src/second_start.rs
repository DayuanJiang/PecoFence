//! What a start of `pecofence.exe` does when PecoFence already runs.

/// Opens the settings window: at a first start once PecoFence is up, at a second start in
/// the running copy. The Store package's second Start menu entry starts PecoFence with it.
pub const OPEN_SETTINGS_ARG: &str = "--open-settings";

/// Makes a fence where the desktop was right-clicked: 「新建栅栏」 in Windows' desktop menu
/// (`platform::desktop_verb`) starts PecoFence with it.
pub const NEW_FENCE_ARG: &str = "--new-fence";

/// What the second process does before it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondStart {
    /// Nothing: it was started with an argument of its own (the sign-in task's
    /// `--autostart`, an older ZIP edition's `--update-probe`), or by the Store package's
    /// startup task.
    Quiet,
    /// It asks the running copy for its settings window. `asked`: the start named the window
    /// ([`OPEN_SETTINGS_ARG`]), so the running copy's age does not matter; a plain second
    /// start within the running copy's first seconds is one of two autostart entries.
    Settings { asked: bool },
    /// It asks the running copy for a new fence ([`NEW_FENCE_ARG`]).
    NewFence,
}

/// `args` are the arguments after the program's name.
pub fn second_start(args: &[String], by_startup_task: bool) -> SecondStart {
    match args {
        [] if by_startup_task => SecondStart::Quiet,
        [] => SecondStart::Settings { asked: false },
        [only] if only == OPEN_SETTINGS_ARG => SecondStart::Settings { asked: true },
        // A portable copy's entry names its mode too.
        [.., last] if last == NEW_FENCE_ARG => SecondStart::NewFence,
        _ => SecondStart::Quiet,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn a_plain_second_start_asks_for_settings_unless_the_startup_task_made_it() {
        assert_eq!(
            second_start(&[], false),
            SecondStart::Settings { asked: false }
        );
        assert_eq!(second_start(&[], true), SecondStart::Quiet);
    }

    #[test]
    fn open_settings_alone_asks_whatever_the_running_copys_age() {
        assert_eq!(
            second_start(&args(&["--open-settings"]), false),
            SecondStart::Settings { asked: true }
        );
    }

    #[test]
    fn the_desktop_menus_entry_asks_for_a_new_fence() {
        for list in [&["--new-fence"][..], &["--portable", "--new-fence"]] {
            assert_eq!(second_start(&args(list), false), SecondStart::NewFence);
        }
    }

    #[test]
    fn any_other_argument_keeps_the_second_start_quiet() {
        for list in [
            &["--autostart"][..],
            &["--update-probe"],
            &["--portable"],
            &["--open-settings", "--portable"],
            &["--light", "--open-settings"],
        ] {
            assert_eq!(
                second_start(&args(list), false),
                SecondStart::Quiet,
                "{list:?}"
            );
        }
    }
}
