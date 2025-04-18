// ?? lib.rs can be compiled into the template so that it can be executed client-side
// ?? this is useful for inexpensive operations or functions that don't depend on access
// ?? to the application context/components.

// ** it is possible that client side operations could be set up to access storage/proxy
// ** queries/requests, they would just have to do server validation for each request
// ** and would introduce different performance characteristics if latency is an issue.

use serde::{Deserialize, Serialize};
use std::error::Error;

#[derive(Deserialize)]
pub struct AddAccepts {
    pub a: u8,
    pub b: u8,
}

#[derive(Serialize)]
pub struct AddReturns {
    pub c: u16,
}

pub fn add(args: AddAccepts) -> Result<AddReturns, Box<dyn Error>> {
    Ok(AddReturns {
        c: (args.a + args.b).into(),
    })
}
