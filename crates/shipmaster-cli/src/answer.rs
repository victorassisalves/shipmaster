//! `orq answer <file> <id> <choice> [--note] [--json]` (items 069, 082 and 145): a person
//! answers one entry that `orq pending <file>` lists. The answer is one line appended to
//! `<file>.orq/answers.jsonl` under an exclusive lock; an agent session never answers. With
//! `--note`, the note is read from standard input; without it, standard input is never read.

use shipmaster_app::PendingChoice;
use std::path::PathBuf;
use std::process::ExitCode;

const ANSWER_USAGE: &str =
    "shipmaster: usage: shipmaster answer <file> <id> <choice> [--note] [--json]";

pub(crate) fn answer(args: &[String]) -> ExitCode {
    // Item 082: `--json` may stand anywhere and repeat; the others are positional.
    let json = args.iter().any(|arg| arg == "--json");
    // Item 145: `--note` takes no value, may stand anywhere and is given at most once.
    let notes = args.iter().filter(|arg| *arg == "--note").count();
    if notes > 1 {
        return usage(json);
    }
    let positional: Vec<&String> = args
        .iter()
        .filter(|arg| *arg != "--json" && *arg != "--note")
        .collect();
    // Item 161 (choice 3): two words answer the installation queue.
    let (typed, id, choice) = match positional[..] {
        [file, id, choice] => (Some(file), id, choice),
        [id, choice] => (None, id, choice),
        _ => return usage(json),
    };
    if positional.iter().any(|arg| arg.starts_with('-')) {
        return usage(json);
    }
    let Some(choice) = PendingChoice::parse(choice) else {
        return usage(json);
    };
    let (file, installation) = match typed {
        Some(file) => (PathBuf::from(file), false),
        None => match crate::installed("answer", json) {
            Ok(Some(file)) => (file, true),
            Ok(None) => return usage(json),
            Err(code) => return code,
        },
    };
    let program = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .unwrap_or_else(|_| PathBuf::from("shipmaster"));
    let env = shipmaster_app::rules::Environment::read();
    let answered = if notes == 1 {
        let mut stdin = std::io::stdin().lock();
        shipmaster_app::read::answer_with_note_at(
            &file,
            installation,
            id,
            choice,
            &mut stdin,
            &program,
            &env,
        )
    } else {
        shipmaster_app::read::answer_at(&file, installation, id, choice, &program, &env)
    };
    let answered = match answered {
        Ok(answered) => answered,
        Err(refusal) => return crate::refuse("answer", json, &refusal),
    };
    if json {
        crate::show_json(&shipmaster_app::json::answer_document(
            &answered.view,
            &answered.answer,
            &answered.text,
        ));
    } else {
        crate::show(answered.text);
    }
    ExitCode::SUCCESS
}

pub(crate) fn usage(json: bool) -> ExitCode {
    crate::usage_error("answer", json, ANSWER_USAGE)
}
