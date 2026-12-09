//! The Microsoft Store edition's sign-in task in the Task Scheduler's library
//! (`pecofence_core::signin_task` says what it is and builds its definition). Registered and
//! deleted through the Task Scheduler's COM interface as the signed-in user: no elevation, no
//! other program in between.

use crate::bindings::*;
use pecofence_core::signin_task::{end_boundary, task_name, task_xml};
use windows_core::{BSTR, HRESULT, Result};

/// HRESULT of ERROR_FILE_NOT_FOUND: the library has no task of that name.
const NOT_FOUND: HRESULT = HRESULT(0x8007_0002_u32 as i32);

/// A registration that was made.
pub struct Registered {
    pub name: String,
    pub program: String,
    pub end: String,
    /// The task was there already: this gave it a new end date.
    pub renewed: bool,
}

/// What the task starts: the package's execution alias of the main program. The one in the
/// package's own folder is there whatever the user chose under Windows' "App execution
/// aliases" and is never another package's; without it, the plain alias. `None`: the package
/// has no such alias.
fn program() -> Option<String> {
    let apps = crate::shell::local_app_data()
        .ok()?
        .0
        .join(r"Microsoft\WindowsApps");
    let family = crate::process::package_family_name()?;
    [
        apps.join(family).join("pecofence.exe"),
        apps.join("pecofence.exe"),
    ]
    .into_iter()
    // An alias is a link that only a program start follows: ask about the link itself.
    .find(|path| std::fs::symlink_metadata(path).is_ok())
    .map(|path| path.to_string_lossy().into_owned())
}

fn name() -> String {
    task_name(&std::env::var("USERNAME").unwrap_or_default())
}

/// The Task Scheduler of this PC, as the signed-in user.
fn service() -> Result<ITaskService> {
    let none = VARIANT::default();
    // SAFETY: plain COM calls in the caller's apartment; an empty VARIANT is "not given".
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        service.Connect(&none, &none, &none, &none).ok()?;
        Ok(service)
    }
}

/// The library's root folder.
fn folder() -> Result<ITaskFolder> {
    // SAFETY: plain COM call.
    unsafe { service()?.GetFolder(&BSTR::from("\\")) }
}

/// Registers the signed-in user's task, or gives the one that is there a new end date.
/// `Ok(None)`: the package has no alias to start. Asks the Task Scheduler: call it on a worker.
pub fn register() -> Result<Option<Registered>> {
    let Some(program) = program() else {
        return Ok(None);
    };
    let _com = crate::com::MtaGuard::init()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (name, end) = (name(), end_boundary(now));
    let xml = task_xml(&crate::pipe::current_user_sid()?, &program, &end);
    let (folder, path, none) = (folder()?, BSTR::from(name.as_str()), VARIANT::default());
    // SAFETY: plain COM calls; the user and the way it signs in are in the definition.
    let renewed = unsafe {
        let renewed = folder.GetTask(&path).is_ok();
        folder.RegisterTask(
            &path,
            &BSTR::from(xml.as_str()),
            TASK_CREATE_OR_UPDATE,
            &none,
            &none,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &none,
        )?;
        renewed
    };
    Ok(Some(Registered {
        name,
        program,
        end,
        renewed,
    }))
}

/// Deletes the signed-in user's task. `Ok(false)`: there was none.
pub fn delete() -> Result<bool> {
    let _com = crate::com::MtaGuard::init()?;
    let folder = folder()?;
    // SAFETY: plain COM call.
    match unsafe { folder.DeleteTask(&BSTR::from(name().as_str()), 0) } {
        NOT_FOUND => Ok(false),
        other => other.ok().map(|()| true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SID: &str = "S-1-5-21-1111111111-2222222222-3333333333-1001";

    /// The Task Scheduler reads `xml` into a new, empty definition: it parses and checks it.
    /// Nothing is registered.
    fn read_by_the_task_scheduler(xml: &str) -> Result<()> {
        let _com = crate::com::MtaGuard::init()?;
        // SAFETY: plain COM calls.
        unsafe { service()?.NewTask(0)?.SetXmlText(&BSTR::from(xml)).ok() }
    }

    #[test]
    fn the_task_scheduler_takes_the_definition() {
        let program = r"C:\Users\A&B\AppData\Local\Microsoft\WindowsApps\Family_x\pecofence.exe";
        let xml = task_xml(SID, program, &end_boundary(1_796_817_600));
        read_by_the_task_scheduler(&xml).expect("the definition as it is built");
        // The check means something: a value out of its range is refused.
        let wrong = xml.replace("<Priority>4</Priority>", "<Priority>44</Priority>");
        assert_ne!(wrong, xml);
        assert!(read_by_the_task_scheduler(&wrong).is_err());
    }

    /// Reads only: the library is asked for a task that nobody has.
    #[test]
    fn the_library_answers_and_has_no_task_of_a_made_up_user() {
        let _com = crate::com::MtaGuard::init().unwrap();
        let name = BSTR::from(task_name("no such user, a unit test").as_str());
        // SAFETY: plain COM call.
        let task = unsafe { folder().unwrap().GetTask(&name) };
        assert_eq!(task.err().map(|e| e.code()), Some(NOT_FOUND));
    }

    #[test]
    fn a_copy_outside_a_package_has_no_alias_to_start() {
        assert!(crate::process::package_family_name().is_none());
        assert!(program().is_none());
    }
}
