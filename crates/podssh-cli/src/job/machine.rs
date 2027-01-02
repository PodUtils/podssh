//! Machine replies keep their own stdout, including when a connection fails.
use super::*;
use serde_json::json;

pub(super) fn run(args: &JobArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut answer = Vec::new();
    let code = super::run(args, &mut answer, err);
    if answer.is_empty() && code != 0 {
        let reason = match code {
            64 => "usage",
            78 => "configuration",
            74 => "output",
            _ => "failed",
        };
        let _ = writeln!(answer, "{}", json!({"schema": 1, "reason": reason, "code": code}));
    }
    crate::output::deliver("job", out, err, |out, _| {
        let _ = out.write_all(&answer);
        code
    })
}

pub(super) async fn start(
    handle: &Connection,
    host: &str,
    command: &str,
    (plain, options): (bool, &launch::Options),
    request: Option<&str>,
    json_output: bool,
    out: &mut dyn Write,
) -> Result<(), String> {
    let id = request.map_or_else(new_id, str::to_owned);
    let name = list::dir_name(now_ms(), &id);
    let kind = if plain { "plain" } else { "tmux" };
    let mode = if request.is_some() || json_output { "reserve" } else { "once" };
    let layout = if options.split { "split" } else { "combined" };
    let lines = far::lines(
        handle,
        host,
        &[
            "start",
            &name,
            "-",
            command,
            kind,
            mode,
            layout,
            &format!("{:032x}", rand::random::<u128>()),
            &options.script,
            &options.limit,
        ],
    )
    .await;
    let first = lines.as_ref().ok().and_then(|lines| lines.first());
    if let Some(line) = first
        && let Some(why) = far::refusal(host, line)
    {
        return Err(why);
    }
    let started = first.is_some_and(|line| line == &format!("started {id}"));
    let replay = first.is_some_and(|line| line == &format!("accepted {id}"));
    if !started && !replay {
        if json_output {
            writeln!(out, "{}", json!({"schema":1,"reason":"unknown","code":255,"id":id}))
                .map_err(|e| podssh_ws::text::said(&e))?;
        }
        return Err(format!("start outcome unknown for job {id}; inspect it with job status {host} {id}"));
    }
    if json_output {
        writeln!(out, "{}", json!({"schema":1,"id":id,"reason":"accepted","code":0,"replay":replay}))
            .map_err(|e| podssh_ws::text::said(&e))?;
    } else {
        said_id(out, &id, &format!("job {id} runs on {host}"));
    }
    Ok(())
}
