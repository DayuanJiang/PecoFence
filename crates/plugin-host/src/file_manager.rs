//! The plugin of a file manager (`permissions.fileManager`): its main.js reads the answer of the
//! file manager's window and names the folder. It runs for this one question, in a runtime of its
//! own that has no way to PecoFence, Windows or the network, and is gone afterwards.

use crate::MEMORY_LIMIT;
use rquickjs::{CatchResultExt, Context, Ctx, Function, Runtime};
use std::time::Instant;

/// The folder that `code` (main.js) reads from `answer`, the answer of window `window`; None when
/// it says that the window shows none. Ends at `until`. `log` gets what `console` says.
pub fn folder(
    code: &str,
    answer: &str,
    window: i64,
    until: Instant,
    log: impl Fn(String, String) + 'static,
) -> Result<Option<String>, String> {
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_memory_limit(MEMORY_LIMIT);
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > until)));
    let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
    let run = |ctx: &Ctx| -> rquickjs::Result<Option<String>> {
        let setup: Function = ctx.eval(include_str!("file_manager.js"))?;
        let read: Function = setup.call((Function::new(ctx.clone(), log)?,))?;
        ctx.eval::<(), _>(code)?;
        // (A window's number is far below 2^53, so a JavaScript number holds it.)
        read.call((answer, window as f64))
    };
    ctx.with(|ctx| {
        run(&ctx).catch(&ctx).map_err(|e| {
            let text = e.to_string();
            match Instant::now() > until {
                true => "it took too long".to_string(),
                false => text.lines().next().unwrap_or_default().to_string(),
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn read(code: &str, answer: &str) -> Result<Option<String>, String> {
        let until = Instant::now() + Duration::from_secs(2);
        folder(code, answer, 0x00AB_12CD, until, |_, _| {})
    }

    #[test]
    fn main_js_reads_the_answer_and_knows_the_window() {
        let code = r#"pf.fileManager.folder((answer, window) => {
            const s = JSON.parse(answer);
            const w = s.windows.find((w) => w.hwnd === window);
            return w ? w.path : null;
        });"#;
        let answer = r#"{"windows":[{"hwnd":7,"path":"C:\\a"},{"hwnd":11211469,"path":"C:\\b"}]}"#;
        assert_eq!(read(code, answer), Ok(Some("C:\\b".into())));
        assert_eq!(read(code, r#"{"windows":[]}"#), Ok(None));
        // A whole text as it came (Total Commander, XYplorer).
        let plain = "pf.fileManager.folder((answer) => answer);";
        assert_eq!(read(plain, r"C:\文件"), Ok(Some(r"C:\文件".into())));
        assert_eq!(read(plain, ""), Ok(None));
    }

    #[test]
    fn what_goes_wrong_is_said() {
        let of = |code: &str| read(code, "x").unwrap_err();
        assert!(of("").contains("did not call pf.fileManager.folder"));
        assert!(of("pf.fileManager.folder(() => 7)").contains("returns a path, or null"));
        assert!(of("pf.fileManager.folder((a) => JSON.parse(a).path)").contains("Error"));
        assert!(of("this is no JavaScript").contains("Error"));
        assert!(of("pf.fileManager.folder(async () => 'C:/')").contains("returns a path"));
    }

    #[test]
    fn it_ends_in_time_and_within_its_memory() {
        let start = Instant::now();
        let until = start + Duration::from_millis(100);
        let endless = folder(
            "pf.fileManager.folder(() => { for (;;); })",
            "x",
            1,
            until,
            |_, _| {},
        );
        assert_eq!(endless, Err("it took too long".into()));
        assert!(start.elapsed() < Duration::from_secs(2));
        let hog = "pf.fileManager.folder(() => { const a = []; for (;;) a.push('x'.repeat(1e5) + a.length); })";
        assert!(read(hog, "x").is_err());
    }

    #[test]
    fn it_reaches_nothing_and_the_console_is_heard() {
        let code = r#"console.log("seen", { a: 1 });
            pf.fileManager.folder(() => [typeof pf.http, typeof pf.run, typeof pf.data, Object.keys(pf).join()].join("/"));"#;
        let said = Arc::new(Mutex::new(Vec::new()));
        let to = said.clone();
        let until = Instant::now() + Duration::from_secs(2);
        let path = folder(code, "x", 1, until, move |level, text| {
            to.lock().unwrap().push(format!("{level}: {text}"))
        });
        assert_eq!(
            path,
            Ok(Some("undefined/undefined/undefined/fileManager".into()))
        );
        assert_eq!(*said.lock().unwrap(), [r#"log: seen {"a":1}"#]);
    }
}
