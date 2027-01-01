//! A bounded mux caller must be able to leave a blocked terminal or pipe.
use crate::tree::Parsed;
use podssh_ssh::warm::bounded::Writer;
use std::io::{self, Write};

type Sinks = (Box<dyn Write>, Box<dyn Write>);

pub(super) fn writers(parsed: &mut Parsed) -> io::Result<Sinks> {
    if let Parsed::Mux(args) = parsed
        && let Some(limit) = crate::mux::given::output_limit(args)
    {
        if args.machines.all || args.machines.each.is_some() {
            // The last row may describe the deadline itself. Bound blocked writes
            // independently so that the deadline cannot swallow that row.
            return Ok((
                Box::new(Writer::new(io::stdout(), limit, None)?),
                Box::new(Writer::new(io::stderr(), limit, None)?),
            ));
        }
        let end = std::time::Instant::now() + limit;
        args.deadline = Some(end);
        let output_end = end - crate::mux::given::report_time(limit);
        Ok((
            Box::new(Writer::new(io::stdout(), limit, Some(output_end))?),
            Box::new(Writer::new(io::stderr(), limit, Some(end))?),
        ))
    } else {
        Ok((Box::new(io::stdout()), Box::new(io::stderr())))
    }
}
