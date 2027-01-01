//! A bounded mux caller must be able to leave a blocked terminal or pipe.
use crate::tree::Parsed;
use podssh_ssh::warm::bounded::Writer;
use std::io::{self, Write};

type Sinks = (Box<dyn Write>, Box<dyn Write>);

pub(super) fn writers(parsed: &mut Parsed) -> io::Result<Sinks> {
    if let Parsed::Mux(args) = parsed
        && let Some(limit) = crate::mux::given::output_limit(args)
    {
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
