//! The Microsoft Store edition's sign-in task: what it is called, its definition as the Task
//! Scheduler's XML, and when it is registered. Windows starts a package's own startup task late
//! (after the Run entries, 27 to 46 s after the sign-in on a PC with ten of them); a task of the
//! Task Scheduler runs about 2 s after it. The package's startup task stays as the fallback.
//!
//! Nothing here touches Windows: `pecofence_platform::signin_task` registers what this builds.

use crate::brand::NAME;

/// The task's trigger ends this many days after its last renewal (each start renews it), and
/// Windows deletes a task whose trigger has ended. An uninstall cannot remove the task (a
/// package runs nothing then): it starts nothing from then on and is gone after this time.
pub const VALID_DAYS: u64 = 30;

/// The argument of a start by the task: make sure the fences run, never open a window.
pub const AUTOSTART_ARG: &str = "--autostart";

/// What a read of Windows' startup switch for the package is followed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Register the task, or renew the one that is there.
    Register,
    Delete,
    /// Not a package the Store signed (a test package, a build of our own): no task, ever.
    Leave,
}

pub fn step(startup_on: bool, store_signed: bool) -> Step {
    match (store_signed, startup_on) {
        (false, _) => Step::Leave,
        (true, true) => Step::Register,
        (true, false) => Step::Delete,
    }
}

/// The task's name in the Task Scheduler's library. The names there are shared by all users of
/// the PC, so each user's task carries the user's name; a task name cannot hold `\/:*?"<>|`.
pub fn task_name(user: &str) -> String {
    let user: String = user
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    format!("{NAME} start at sign-in ({user})")
}

/// The end of the trigger for a registration at `now` (seconds of the Unix clock): midnight UTC
/// of the day after [`VALID_DAYS`] days, so never less than that many days ahead.
pub fn end_boundary(now: u64) -> String {
    let day = crate::config_store::yyyy_mm_dd((now + (VALID_DAYS + 1) * 86_400) as i64);
    format!("{day}T00:00:00Z")
}

fn xml_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The task's definition. `sid`: the user it is for, the only one whose sign-in starts it and
/// the one it runs as (with that user's own rights, in that user's session). `program` with
/// [`AUTOSTART_ARG`] is its action; `end` is [`end_boundary`].
///
/// Three settings differ from the Task Scheduler's defaults on purpose. Priority 4: the default 7
/// starts the program below normal priority with low disk priority, and what is opened from a
/// fence inherits that. The two battery settings off: by default a task does not start on battery
/// and is ended when the PC goes on battery. No time limit: by default a task is ended after
/// three days.
pub fn task_xml(sid: &str, program: &str, end: &str) -> String {
    let (sid, program) = (xml_text(sid), xml_text(program));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>{NAME}</Author>
    <Description>{NAME}: starts {NAME} when you sign in to Windows. {NAME} keeps this task while its setting "Start with Windows" is on and deletes it when you turn that setting off, in {NAME}'s settings or in Windows Settings &gt; Apps &gt; Startup. Without {NAME} on this PC the task starts nothing, and Windows deletes it after the trigger's end date.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <EndBoundary>{end}</EndBoundary>
      <UserId>{sid}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <DeleteExpiredTaskAfter>PT0S</DeleteExpiredTaskAfter>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
      <Arguments>{AUTOSTART_ARG}</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SID: &str = "S-1-5-21-1111111111-2222222222-3333333333-1001";
    const PROGRAM: &str =
        r"C:\Users\A&B\AppData\Local\Microsoft\WindowsApps\Family_x\pecofence.exe";

    fn xml() -> String {
        task_xml(SID, PROGRAM, "2027-01-09T00:00:00Z")
    }

    /// The text of the one element `name` (the test fails when there are two or none).
    fn element(xml: &str, name: &str) -> String {
        let (open, close) = (format!("<{name}>"), format!("</{name}>"));
        assert_eq!(xml.matches(&open).count(), 1, "one <{name}>");
        let from = xml.find(&open).unwrap() + open.len();
        xml[from..xml.find(&close).unwrap()].to_string()
    }

    #[test]
    fn only_a_store_signed_package_with_startup_on_registers() {
        assert_eq!(step(true, true), Step::Register);
        assert_eq!(step(false, true), Step::Delete);
        // A test package or a build of our own never registers and never deletes.
        assert_eq!(step(true, false), Step::Leave);
        assert_eq!(step(false, false), Step::Leave);
    }

    #[test]
    fn the_task_runs_as_the_user_without_more_rights() {
        let xml = xml();
        assert_eq!(element(&xml, "LogonType"), "InteractiveToken");
        assert_eq!(element(&xml, "RunLevel"), "LeastPrivilege");
        // No password, no "run whether the user is signed in or not".
        assert!(!xml.contains("Password") && !xml.contains("S4U"));
        assert_eq!(element(&xml, "Hidden"), "false");
    }

    #[test]
    fn only_the_sign_in_of_its_own_user_starts_it() {
        let xml = xml();
        // The trigger and the principal: a trigger without a user would be every user's sign-in
        // (and needs an administrator), so a user who never opened PecoFence gets no start.
        assert_eq!(xml.matches(&format!("<UserId>{SID}</UserId>")).count(), 2);
        assert_eq!(xml.matches("<UserId>").count(), 2);
        assert_eq!(
            xml.matches("Trigger>").count(),
            2,
            "one trigger, the sign-in"
        );
        // The trigger's elements have a fixed order in the Task Scheduler's schema (the common
        // ones first, the end among them, then the user); the rest of the definition has none.
        let trigger =
            &xml[xml.find("<LogonTrigger>").unwrap()..xml.find("</LogonTrigger>").unwrap()];
        assert_eq!(
            trigger.matches('<').count(),
            5,
            "the end and the user, nothing else"
        );
        assert!(trigger.find("<EndBoundary>").unwrap() < trigger.find("<UserId>").unwrap());
    }

    #[test]
    fn the_action_is_the_program_with_the_autostart_argument() {
        let xml = xml();
        assert_eq!(
            element(&xml, "Command"),
            r"C:\Users\A&amp;B\AppData\Local\Microsoft\WindowsApps\Family_x\pecofence.exe"
        );
        assert_eq!(element(&xml, "Arguments"), "--autostart");
        assert_eq!(xml.matches("<Exec>").count(), 1);
    }

    #[test]
    fn the_settings_that_differ_from_the_defaults() {
        let xml = xml();
        assert_eq!(element(&xml, "ExecutionTimeLimit"), "PT0S");
        assert_eq!(element(&xml, "Priority"), "4");
        assert_eq!(element(&xml, "DisallowStartIfOnBatteries"), "false");
        assert_eq!(element(&xml, "StopIfGoingOnBatteries"), "false");
        assert_eq!(element(&xml, "MultipleInstancesPolicy"), "IgnoreNew");
    }

    #[test]
    fn the_task_ends_and_is_deleted_by_windows() {
        let xml = xml();
        assert_eq!(element(&xml, "EndBoundary"), "2027-01-09T00:00:00Z");
        assert_eq!(element(&xml, "DeleteExpiredTaskAfter"), "PT0S");
        // 2026-12-09 12:00:00 UTC: 30 days later is 2027-01-08 12:00, the end is the midnight after.
        assert_eq!(end_boundary(1_796_817_600), "2027-01-09T00:00:00Z");
        assert_eq!(end_boundary(1_796_817_600 + 43_199), "2027-01-09T00:00:00Z");
        assert_eq!(end_boundary(1_796_817_600 + 43_200), "2027-01-10T00:00:00Z");
    }

    #[test]
    fn the_definition_is_well_formed() {
        let xml = xml();
        // Every opened element is closed in order (no attribute holds a '>').
        let mut open = Vec::new();
        for tag in xml
            .split('<')
            .skip(2)
            .map(|part| part.split('>').next().unwrap())
        {
            match tag.strip_prefix('/') {
                Some(name) => assert_eq!(open.pop(), Some(name), "</{name}>"),
                None => open.push(tag.split(' ').next().unwrap()),
            }
        }
        assert!(open.is_empty(), "left open: {open:?}");
        assert!(
            element(&xml, "Description")
                .starts_with("PecoFence: starts PecoFence when you sign in")
        );
    }

    #[test]
    fn the_name_says_what_it_is_and_whose() {
        assert_eq!(task_name("alice"), "PecoFence start at sign-in (alice)");
        assert_eq!(
            task_name(r"a\b/c:d"),
            "PecoFence start at sign-in (a_b_c_d)"
        );
    }
}
